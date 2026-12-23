# Copyright (C) 2026 Mihawk-99
# SPDX-License-Identifier: GPL-3.0-or-later
"""Queue, incrementally update or collect the isolated Rust runners."""
import argparse
import datetime
import ftplib
import hashlib
import io
import json
import re
import time
from pathlib import Path

from ps5_console import load_settings
from rust_metrics import comparison, markdown, summarize

TITLE = "PPSA99032"
EXTENDED = "PPSA99033"
PRESENTATION = ("PPSA99042", "PPSA99044")
REFERENCES = ("PPSA99040", "PPSA99041")
EXTENDED_TITLES = (EXTENDED, "PPSA99037", *REFERENCES)
QUEUE = "rust-queue.txt"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def parse_queue(data, extended=False):
    jobs = []
    limit = 256 if extended else 32
    colors = ("clear", "triangle", "indexed", "texture") if extended else ("clear", "triangle")
    if len(data) > (8192 if extended else 2048):
        raise ValueError("Queue exceeds input capacity")
    for raw in data.decode("ascii").split("\n"):
        line = raw.strip()
        if not line:
            continue
        name, value = line.split(" ")
        if name == "buffer" and value.isdecimal():
            arg = int(value)
            if arg not in range(4, 1048577, 4):
                raise ValueError(line)
        elif extended and name == "compute" and value.isdecimal() and 1 <= int(value) <= 64:
            arg = int(value)
        elif name in colors and re.fullmatch("[0-9a-fA-F]{8}", value):
            arg = int.from_bytes(bytes.fromhex(value), "little")
            if name == "indexed" and arg == 0xff000000:
                raise ValueError("Indexed triangle must contrast with the background")
            if name == "triangle" and arg == 0xff0000ff:
                raise ValueError("Triangle must contrast with the background")
        else:
            raise ValueError(line)
        jobs.append((name, arg))
    if not 1 <= len(jobs) <= limit:
        raise ValueError(f"Expected 1 to {limit} cases")
    return jobs


class Remote:
    def __init__(self, settings, title=TITLE):
        self.title = title
        self.cfg = settings
        self.ftp = None

    def connect(self):
        ftp = ftplib.FTP(timeout=15)
        ftp.connect(self.cfg["host"], self.cfg["ftp_port"])
        ftp.login(self.cfg["ftp_user"], self.cfg["ftp_password"])
        if "disabled" not in ftp.sendcmd("SELF") and "disabled" not in ftp.sendcmd("SELF"):
            raise RuntimeError("Raw transfer unavailable")
        ftp.cwd("/data/homebrew/" + self.title)
        self.ftp = ftp

    def transfer(self, name, content=None):
        for attempt in range(5):
            try:
                if self.ftp is None:
                    self.connect()
                if content is not None:
                    self.ftp.storbinary("STOR " + name, io.BytesIO(content), 131072)
                data = bytearray()
                self.ftp.retrbinary("RETR " + name, data.extend, 131072)
                if content is not None and digest(data) != digest(content):
                    raise OSError("SHA-256 mismatch")
                return bytes(data)
            except ftplib.error_perm:
                raise
            except ftplib.all_errors:
                if self.ftp:
                    self.ftp.close()
                self.ftp = None
                if attempt == 4:
                    raise
                time.sleep(1)


def check(events, jobs, revision):
    lines = [json.loads(line) for line in events.splitlines()]
    if not lines or lines[0] != {"build": revision, "jobs": len(jobs)} or len(lines) != 1 + 2 * len(jobs):
        raise ValueError("Incomplete or incompatible run")
    for i, (kind, arg) in enumerate(jobs, 1):
        start, end = lines[2*i-1:2*i+1]
        if start != {"id": i, "case": kind, "arg": arg, "status": "RUN"} or end["id"] != i:
            raise ValueError(f"Unexpected job {i}")
        if end["status"] != "PASS":
            raise ValueError(f"Case {i} {end['status']}")


def expected_data(kind, arg):
    if kind == "compute":
        words = [((3*i+7) ^ 0x5a39c7e1) + i if i < 64*arg else 0xa5a5a5a5 for i in range(4096)]
    else:
        width = {"indexed": 32, "texture": 128}.get(kind, 64)
        height = 4096 // width
        words = []
        for y in range(height):
            for x in range(width):
                inside = (x + 0.5) / (width / 2) + (y + 0.5) / height < 1
                pixel = arg
                if kind == "triangle" and inside:
                    pixel = 0xff0000ff
                elif kind == "indexed" and not inside:
                    pixel = 0xff000000
                elif kind == "texture":
                    pixel ^= ((0, 255), (65280, 16711680))[y >= 16][x >= 64]
                words.append(pixel)
    return b"".join(word.to_bytes(4, "little") for word in words)


def wait_for_runner(remote, out, seconds):
    """Poll the small stage log before downloading a snapshot of the batch."""
    deadline = time.monotonic() + seconds
    while True:
        data = remote.transfer("rust-radv.txt")
        stages = data.splitlines()
        failed = (b"rust or report failed", b"Vulkan log unavailable", b"Vulkan init failed")
        if any(stage in failed for stage in stages):
            (out / "rust-radv.txt").write_bytes(data)
            raise ValueError("Runner failed, see rust-radv.txt")
        if b"service loop reached after initial flip" in stages:
            return
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            (out / "rust-radv.txt").write_bytes(data)
            raise TimeoutError("Runner still incomplete, see rust-radv.txt")
        time.sleep(min(1, remaining))


def collect(remote, out, revision):
    for name in (QUEUE, "rust-cases.jsonl", "vulkan-init.txt", "rust-radv.txt", "rust-probe.txt"):
        (out / name).write_bytes(remote.transfer(name))
    jobs = parse_queue((out / QUEUE).read_bytes(), remote.title in EXTENDED_TITLES)
    check((out / "rust-cases.jsonl").read_bytes(), jobs, revision)
    if remote.title in REFERENCES:
        text = (out / "vulkan-init.txt").read_text(encoding="utf-8")
        metrics = summarize(text)
        banner = f"{remote.title} build={revision} jobs={len(jobs)} "
        if metrics["revision"] != revision or not any(line.startswith(banner) for line in text.splitlines()):
            raise ValueError("Unexpected reference title, build or queue length")
        if not (out / "rust-probe.txt").read_bytes().rstrip().endswith(b"\nresult=OK"):
            raise ValueError("Rust callback failed")

    for i, (kind, arg) in enumerate(jobs, 1):
        if kind == "buffer":
            continue
        expected = expected_data(kind, arg)
        suffix = "words" if kind == "compute" else "rgba"
        for side in ("cpp", "rust"):
            name = f"case-{i:02}-{side}.{suffix}"
            data = remote.transfer(name)
            (out / name).write_bytes(data)
            if expected != data:
                raise ValueError(f"Unexpected readback in {name}")
    if not (out / "vulkan-init.txt").read_bytes().rstrip().endswith(b"\nresult=OK"):
        raise ValueError("Initialization or cleanup incomplete")
    if remote.title in REFERENCES:
        (out / "metrics.json").write_text(json.dumps(metrics, indent=2) + "\n", encoding="utf-8")
        baseline = Path(__file__).resolve().parents[1] / "docs/rust/RUST_1_0_0_MANIFEST.json"
        if baseline.is_file():
            report = comparison(metrics, remote.title, json.loads(baseline.read_bytes()))
            (out / "comparison.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
            (out / "comparison.md").write_text(markdown(report), encoding="utf-8")
    print(len(jobs), "cases verified")


def collect_graphics(remote, out, revision, seconds):
    from rust_graphics import summarize as graphics_summary, write_csv

    deadline = time.monotonic() + seconds
    while True:
        data = remote.transfer("vulkan-init.txt")
        if data.rstrip().endswith((b"result=OK", b"result=FAIL")):
            break
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            (out / "vulkan-init.txt").write_bytes(data)
            raise TimeoutError("Graphics run incomplete")
        time.sleep(min(2, remaining))
    (out / "vulkan-init.txt").write_bytes(data)
    report = graphics_summary(data.decode("utf-8"))
    if report["revision"] != revision or report["title"] != remote.title:
        raise ValueError("Unexpected graphics title or revision")
    probe = remote.transfer("rust-probe.txt")
    (out / "rust-probe.txt").write_bytes(probe)
    if not probe.rstrip().endswith(b"\nresult=OK"):
        raise ValueError("Rust callback failed")
    report["log_sha256"] = digest(data)
    (out / "graphics.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    write_csv(out / "graphics.csv", report)
    print(report["frames"], "frames verified")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("build", type=Path, help="Rust runner build folder")
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--queue", type=Path, help="Replace only the queue for the next launch")
    group.add_argument("--update", action="store_true", help="Update changed files of the closed runner")
    group.add_argument("--wait", type=int, metavar="SECONDS", help="Wait for the running batch before collecting")
    args = parser.parse_args()
    if args.wait is not None and args.wait <= 0:
        parser.error("--wait must be positive")
    build = args.build.resolve()
    titles = [t for t in (TITLE, *EXTENDED_TITLES, *PRESENTATION) if (build / "artifacts" / t).is_dir()]
    if len(titles) != 1:
        raise ValueError("Expected exactly one Rust runner package")
    title = titles[0]
    if title in PRESENTATION:
        if args.queue:
            parser.error("Presentation titles do not consume batch queues")
        if not args.update and not (build / "reports/host-present/graphics.json").is_file():
            parser.error("Expected a validated stress build")
    root = build / "artifacts" / title
    param = "sce_sys/param.json"
    if json.loads((root / param).read_bytes())["titleId"] != title:
        raise ValueError("Unexpected package")
    revision = (build / "reports/manifest.txt").read_text().split()[0].split("=")[1]
    stamp = datetime.datetime.now(datetime.timezone.utc).strftime("%Y%m%d-%H%M%S-%f")
    out = build.parent / stamp
    out.mkdir()
    print(out)
    remote = Remote(load_settings(), title)
    try:
        if json.loads(remote.transfer(param))["titleId"] != title:
            raise ValueError("Unexpected remote title")
        if args.update:
            manifest = {line[66:]: line[:64] for line in (build / "SHA256SUMS").read_text().splitlines()}
            paths = sorted(p for p in root.rglob("*") if p.is_file())
            if any(digest(p.read_bytes()) != manifest.get(p.relative_to(build).as_posix()) for p in paths):
                raise ValueError("Local artifact hash mismatch")
            with (out / "update.log").open("w") as log:
                for path in paths:
                    name = path.relative_to(root).as_posix()
                    if name == QUEUE:
                        continue
                    data = path.read_bytes()
                    changed = remote.transfer(name) != data
                    if changed:
                        remote.transfer(name, data)
                    print(digest(data), name, "updated" if changed else "same", file=log, flush=True)
        elif title in PRESENTATION:
            collect_graphics(remote, out, revision, args.wait or 0)
        elif args.queue:
            data = args.queue.read_bytes()
            parse_queue(data, title in EXTENDED_TITLES)
            (out / "previous.txt").write_bytes(remote.transfer(QUEUE))
            (out / QUEUE).write_bytes(remote.transfer(QUEUE, data))
        else:
            if args.wait:
                wait_for_runner(remote, out, args.wait)
            collect(remote, out, revision)
    finally:
        if remote.ftp:
            remote.ftp.close()
        with (out / "SHA256SUMS").open("w", newline="\n") as sums:
            for path in sorted(out.iterdir()):
                if path.name != "SHA256SUMS":
                    print(digest(path.read_bytes()), path.name, sep="  ", file=sums)


if __name__ == "__main__":
    main()
