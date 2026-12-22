# Copyright (C) 2026 Mihawk-99
# SPDX-License-Identifier: GPL-3.0-or-later
"""Emit the deterministic PPSA99033 default queue as ASCII."""
import sys


def jobs():
    sizes = {4, 8, 12, 1048572, 1048576}
    for power in range(4, 20):
        for delta in (-4, 0, 4):
            sizes.add((1 << power) + delta)
    sizes.update(3 * (1 << power) for power in range(5, 17))
    for size in sorted(sizes):
        yield f"buffer {size}"
    for name in ("clear", "triangle", "indexed", "texture"):
        for i in range(32):
            color = bytes(((17*i+1) % 256, (73*i+19) % 256, 255-7*i, (255-9*i) % 256))
            yield f"{name} {color.hex()}"
    for groups in range(1, 65):
        yield f"compute {groups}"


if __name__ == "__main__":
    queue = list(jobs())
    assert len(set(queue)) == len(queue) == 256
    sys.stdout.buffer.write(("\n".join(queue) + "\n").encode("ascii"))
