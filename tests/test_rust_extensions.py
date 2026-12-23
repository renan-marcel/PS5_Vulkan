# Copyright (C) 2026 Mihawk-99
# SPDX-License-Identifier: GPL-3.0-or-later
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
from rust_extensions import parse


class ExtensionsTest(unittest.TestCase):
    def test_report(self):
        report = """PPSA99039 build=0123456789012345678901234567890123456789
count instance result=0 n=1
extension instance VK_KHR_surface 25
enable surface=1 display=0
end vkCreateInstance result=0
end Rust Vulkan ABI and query match=1
count device result=0 n=1
extension device VK_KHR_swapchain 70
begin reject VK_PS5VK_missing_probe
reject result=-7
enable swapchain=1
end vkCreateDevice result=0
end vkGetDeviceQueue valid=1
end vkDestroyDevice
end vkDestroyInstance
result=OK
"""
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "report.txt"
            path.write_text(report)
            _, entries = parse(path, "PPSA99039")
            self.assertEqual(entries, {("instance", "VK_KHR_surface"): 25,
                                       ("device", "VK_KHR_swapchain"): 70})
            for old, new in (("n=1", "n=2"), ("end vkDestroyDevice", ""), ("result=OK", ""),
                             ("-7", "0"), ("swapchain=1", "swapchain=0"), ("99039", "99038"),
                             ("VK_KHR_surface 25", "VK_KHR_surface 25\nextension instance VK_KHR_surface 25")):
                with self.subTest(old=old), self.assertRaises(ValueError):
                    path.write_text(report.replace(old, new))
                    parse(path, "PPSA99039")
