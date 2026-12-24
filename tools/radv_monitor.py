# Copyright (C) 2026 Mihawk-99
# SPDX-License-Identifier: GPL-3.0-or-later
"""Read-only RADV smoke monitor. Run with Python 3 on the workstation."""

import argparse
import datetime
import ftplib
import hashlib
import json
import os
from pathlib import Path
import re
import socket
import subprocess
import threading
import time

from ps5_console import ROOT, load_settings, split_lines

RUST_TITLES = tuple(f"PPSA990{i}" for i in range(30, 45))
TITLES = ("PPSA99014", "PPSA99024", "PPSA99025", *RUST_TITLES)
END = re.compile(r"RADV smoke test ends: (\d+) passed, (\d+) failed")
FAULT = re.compile(r"\b(?:SIGSYS|SIGSEGV|SIGABRT|SIGBUS|SIGILL|signal[: ]+\d+|fatal trap|"
                   r"page fault|gpu fault|backtrace|coredump|CE-\d+-\d+)\b", re.I)


def now():
    return datetime.datetime.now(datetime.timezone.utc).isoformat(timespec="milliseconds")


def parse_report(text):
    result = END.search(text)
    return {"passed": int(result[1]) if result else None,
            "failed": int(result[2]) if result else None,
            "failures": [line for line in text.splitlines() if line.startswith("FAIL ")],
            "last_line": text.splitlines()[-1] if text else ""}


def report_filename(title):
    return "vulkan-init.txt" if title in RUST_TITLES else "radv-smoke.txt"


def classify(line):
    if FAULT.search(line):
        return "fault"
    if END.search(line):
        return "end"
    if "RADV smoke test starts" in line:
        return "start"
    if "[radv-smoke" in line and "FAIL " in line:
        return "failure"
    if any(title in line for title in TITLES) or "mode query result" in line:
        return "context"
    return None


class Recorder:
    def __init__(self, folder):
        self.logs = folder / "logs"
        self.reports = folder / "reports"
        for path in (self.logs, self.reports, folder / "artifacts"):
            path.mkdir()
        self.lock = threading.RLock()
        self.state = {"started": now(), "titles": {}, "live_fault_lines": 0,
                      "live_ends": 0, "live_starts": 0, "connections": {}}
        self.previous = {}
        self.step_lines = {}
        self.state["steps"] = {}

    def event(self, kind, message):
        with self.lock:
            entry = f"{now()} [{kind}] {message}"
            with (self.logs / "events.log").open("a", encoding="utf8") as stream:
                print(entry, file=stream)
            print(entry, flush=True)
            temp = self.reports / "summary.tmp"
            temp.write_text(json.dumps(self.state, indent=2), encoding="utf8")
            temp.replace(self.reports / "summary.json")

    def connection(self, source, status):
        with self.lock:
            if self.state["connections"].get(source) != status:
                self.state["connections"][source] = status
                self.event(source, status)

    def steps(self, title, modified, data):
        # A read can race the writer. Publish only newline-terminated records.
        complete = data[:data.rfind(b"\n") + 1]
        lines = complete.decode("utf8", "replace").splitlines()
        old = self.step_lines.get(title, [])
        if not lines or lines == old:
            return
        new = lines[len(old):] if lines[:len(old)] == old else lines
        self.step_lines[title] = lines
        self.snapshot(title, modified, complete, stream="steps")
        for line in new:
            self.event("step/" + title, line)

    def snapshot(self, title, modified, data, stream="titles"):
        label = title if stream == "titles" else title + "-steps"
        digest = hashlib.sha256(data).hexdigest()
        key = modified, digest
        if self.previous.get(label) == key:
            return
        with self.lock:
            self.previous[label] = key
            number = self.state[stream].get(title, {}).get("snapshot", 0) + 1
            name = f"{label}-{number:04}.txt"
            (self.logs / name).write_bytes(data)
            with (self.logs.parent / "SHA256SUMS").open("a", encoding="ascii") as sums:
                print(f"{digest}  logs/{name}", file=sums)
            text = data.decode("utf8", "replace")
            report = parse_report(text) if stream == "titles" else {"last_line": text.splitlines()[-1]}
            if stream == "titles" and title in {"PPSA99030", "PPSA99036"}:
                report["fill"] = ("OK" if "Rust fill result=0 verified_bytes=4096" in text.splitlines()
                                  and report["last_line"] == "result=OK" else "unconfirmed")
            if stream == "titles" and title == "PPSA99031":
                matched = all(f"compare bytes={size} match=1" in text.splitlines() for size in (4, 4096))
                report["compare"] = "OK" if matched and report["last_line"] == "result=OK" else "unconfirmed"
            if stream == "titles" and title in ("PPSA99032", "PPSA99033", "PPSA99037", "PPSA99040", "PPSA99041"):
                started = re.findall(r"^case (\d+) begin ", text, re.M)
                ended = dict(re.findall(r"^case (\d+) end (PASS|FAIL|PENDING|SKIP)$", text, re.M))
                report.update(running=int(started[-1]) if started and started[-1] not in ended else None,
                              passed=sum(v == "PASS" for v in ended.values()),
                              failed=sum(v in ("FAIL", "PENDING") for v in ended.values()),
                              skipped=sum(v == "SKIP" for v in ended.values()), cases=ended)
            if stream == "titles" and title in {"PPSA99034", "PPSA99035", "PPSA99042", "PPSA99043", "PPSA99044"}:
                frames = re.findall(r"^frame=(\d+) op=6 image=\d+ result=0$", text, re.M)
                summary = re.search(r"^presentation verified=600 samples=1800 replacements=1 "
                                    r"elapsed_ms=(\d+) rc=0$", text, re.M)
                elapsed = int(summary[1]) if summary else 0
                # Titles built before the counter have neither line.
                rate = re.search(r"^fps pass=0 frames=600 average=(\d+\.\d+) worst=(\d+\.\d+)$", text, re.M)
                panel = re.search(r'^overlay pass=0 text="[^"]+" pixels=\d+ match=1$', text, re.M)
                ok = (frames == [str(i) for i in range(600)] and 8000 <= elapsed <= 30000
                      and bool(rate) == bool(panel)
                      and "presentation cleanup complete" in text.splitlines()
                      and "end vkDestroyDevice" in text.splitlines()
                      and "end vkDestroyInstance" in text.splitlines() and report["last_line"] == "result=OK")
                report.update(frames=len(frames), elapsed_ms=elapsed, presentation="OK" if ok else "unconfirmed")
                if rate:
                    report.update(fps_average=float(rate[1]), fps_worst=float(rate[2]))
            report.update(snapshot=number, file=name, ftp_modified=modified, observed=now())
            self.state[stream][title] = report
            if stream == "titles":
                self.event("baseline" if number == 1 else "snapshot",
                           f"{name} {modified} {report['last_line']}")

    def line(self, line, replay=False):
        source = "backlog" if replay else "live"
        with (self.logs / "klog.log").open("a", encoding="utf8") as stream:
            print(f"{now()} [{source}] {line}", file=stream)
        kind = classify(line)
        if not kind:
            return
        with self.lock:
            if not replay:
                if kind in ("start", "end"):
                    self.state[f"live_{kind}s"] += 1
                if kind == "fault":
                    self.state["live_fault_lines"] += 1
                    self.state["last_fault_line"] = line
            self.event(f"{source}/{kind}", line)


def capture(cfg, recorder, stop):
    while not stop.is_set():
        pending = b""
        try:
            with socket.create_connection((cfg["host"], cfg["klog_port"]), timeout=4) as sock:
                sock.settimeout(0.75)
                recorder.connection("klog", "reading backlog")
                replay = True
                limit = time.monotonic() + 5
                while not stop.is_set():
                    try:
                        chunk = sock.recv(65536)
                    except socket.timeout:
                        chunk = None
                    if replay and (chunk is None or time.monotonic() >= limit):
                        replay = False
                        recorder.connection("klog", "live")
                    if chunk is None:
                        continue
                    if not chunk:
                        raise ConnectionResetError()
                    lines, pending = split_lines(pending, chunk)
                    for line in lines:
                        recorder.line(line, replay)
                return
        except OSError as exc:
            recorder.connection("klog", f"disconnected {type(exc).__name__}")
        finally:
            if pending:
                recorder.line(pending.decode("utf8", "replace"), replay)
        stop.wait(2)


def poll(cfg, recorder, stop):
    while not stop.is_set():
        try:
            with ftplib.FTP(timeout=5) as ftp:
                ftp.connect(cfg["host"], cfg["ftp_port"])
                ftp.login(cfg["ftp_user"], cfg["ftp_password"])
                recorder.connection("ftp", "connected")
                while not stop.is_set():
                    for title in TITLES:
                        try:
                            ftp.cwd("/data/homebrew/" + title)
                            files = dict(ftp.mlsd())
                            if "radv-steps.txt" in files:
                                steps = bytearray()
                                ftp.retrbinary("RETR radv-steps.txt", steps.extend)
                                recorder.steps(title, files["radv-steps.txt"].get("modify", ""), steps)
                            filename = report_filename(title)
                            if filename not in files:
                                recorder.connection(title, "waiting for report")
                                continue
                            modified = files[filename].get("modify", "")
                            data = bytearray()
                            ftp.retrbinary("RETR " + filename, data.extend)
                            recorder.snapshot(title, modified, data)
                            recorder.connection(title, "reading")
                        except ftplib.error_perm as exc:
                            recorder.connection(title, "FTP " + str(exc)[:3])
                    stop.wait(1)
        except ftplib.all_errors as exc:
            recorder.connection("ftp", f"disconnected {type(exc).__name__}")
            stop.wait(3)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--seconds", type=int, default=1800, help="0 monitors until stopped")
    parser.add_argument("--output", type=Path, default=ROOT.parent / "output" / "vulkan-rust")
    args = parser.parse_args()
    if args.seconds < 0:
        parser.error("--seconds must be nonnegative")
    cfg = load_settings()
    rev = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    stamp = datetime.datetime.now(datetime.timezone.utc).strftime("%Y%m%d-%H%M%S")
    folder = args.output / rev[:7] / "radv" / "host" / stamp
    folder.mkdir(parents=True)
    recorder = Recorder(folder)
    recorder.state.update(monitor_revision=rev, seconds=args.seconds, pid=os.getpid())
    recorder.event("monitor", f"{folder} | Ctrl+C or create STOP in this directory")
    stop = threading.Event()
    threads = [threading.Thread(target=fn, args=(cfg, recorder, stop)) for fn in (capture, poll)]
    for thread in threads:
        thread.start()
    start = time.monotonic()
    try:
        while not args.seconds or time.monotonic() - start < args.seconds:
            if (folder / "STOP").exists():
                break
            if not all(t.is_alive() for t in threads):
                raise RuntimeError("monitor worker stopped unexpectedly")
            stop.wait(0.5)
    except KeyboardInterrupt:
        pass
    finally:
        stop.set()
        for thread in threads:
            thread.join()
        recorder.state.update(stopped=now(), duration_seconds=round(time.monotonic() - start, 2))
        recorder.event("monitor", "stopped")


if __name__ == "__main__":
    main()
