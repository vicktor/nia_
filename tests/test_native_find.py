#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Compile the real find controller and native field, with an isolated fake service."""
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]


@unittest.skipUnless(sys.platform == "darwin", "Requires AppKit and SwiftUI")
class NativeFindTests(unittest.TestCase):
    def test_find_lifecycle_and_native_field_focus(self):
        compiler = shutil.which("swiftc")
        if not compiler:
            self.skipTest("Swift compiler unavailable")
        with tempfile.TemporaryDirectory(prefix="nia-find-tests-") as directory:
            binary = Path(directory) / "find-tests"
            build = subprocess.run([compiler, "-parse-as-library",
                str(ROOT / "native/Sources/NiaScreenDecoder.swift"),
                str(ROOT / "native/Sources/NiaTerminalFind.swift"),
                str(ROOT / "native/Tests/NiaTerminalFindTests.swift"), "-o", str(binary)],
                capture_output=True, text=True, timeout=90)
            self.assertEqual(build.returncode, 0, build.stdout + build.stderr)
            result = subprocess.run([str(binary)], capture_output=True, text=True, timeout=20)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)


if __name__ == "__main__":
    unittest.main()
