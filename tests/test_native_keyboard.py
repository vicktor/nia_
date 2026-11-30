#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Test real AppKit key handling and feed its bytes to isolated Zsh/Bash PTYs.

No windows are shown and no user sessions, preferences or shell files are used.
Run: python3 -m unittest discover -s tests -p test_native_keyboard.py -v
"""
import json
import os
from pathlib import Path
import pty
import select
import shlex
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import unittest

ROOT = Path(__file__).resolve().parents[1]


@unittest.skipUnless(sys.platform == "darwin", "Requires AppKit")
class NativeKeyboardTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        compiler = shutil.which("swiftc")
        if not compiler:
            raise unittest.SkipTest("Swift compiler unavailable")
        cls.build = tempfile.TemporaryDirectory(prefix="nia-keyboard-build-")
        cls.addClassCleanup(cls.build.cleanup)
        binary = Path(cls.build.name) / "keyboard-tests"
        sources = ["NiaScreenDecoder.swift", "NiaTerminalGeometry.swift", "NiaTerminalCursor.swift",
                   "NiaTerminalView.swift", "NiaTerminalLink.swift"]
        result = subprocess.run(
            [compiler, "-parse-as-library", str(ROOT / "native/Tests/NiaKeyboardTests.swift"),
             *[str(ROOT / "native/Sources" / name) for name in sources], "-o", str(binary)],
            capture_output=True, text=True, timeout=90)
        if result.returncode:
            raise AssertionError(result.stdout + result.stderr)
        cls.native = subprocess.run([str(binary)], capture_output=True, text=True, timeout=15)

    def test_shortcuts_respect_focus_modifiers_and_existing_input(self):
        self.assertEqual(self.native.returncode, 0, self.native.stdout + self.native.stderr)
        self.assertEqual(set(json.loads(self.native.stdout)), {"wordLeft", "wordRight", "lineStart", "lineEnd"})

    def test_native_shortcuts_edit_without_submitting_in_zsh_and_bash(self):
        self.assertEqual(self.native.returncode, 0, self.native.stdout + self.native.stderr)
        keys = {name: bytes(value) for name, value in json.loads(self.native.stdout).items()}
        for shell, args, binding in [
            ("/bin/zsh", ["-f", "-i"], "bindkey -e"),
            ("/bin/bash", ["--noprofile", "--norc", "-i"], "set -o emacs"),
        ]:
            with self.subTest(shell=shell), tempfile.TemporaryDirectory(prefix="nia-keyboard-pty-") as directory:
                home = Path(directory)
                ready = home / "ready"
                output = home / "result"
                pid, master = pty.fork()
                if pid == 0:
                    os.chdir(home)
                    os.execve(shell, [shell, *args], {
                        "HOME": directory, "ZDOTDIR": directory, "PATH": "/usr/bin:/bin",
                        "TERM": "xterm-256color", "LC_ALL": "en_US.UTF-8", "PS1": "",
                    })
                transcript = bytearray()

                def drain_until(condition, timeout=3):
                    deadline = time.monotonic() + timeout
                    while time.monotonic() < deadline:
                        if condition():
                            return True
                        if select.select([master], [], [], 0.02)[0]:
                            try:
                                data = os.read(master, 65536)
                            except OSError:
                                break
                            if not data:
                                break
                            transcript.extend(data)
                    return condition()

                try:
                    setup = f"{binding}; printf ready > {shlex.quote(str(ready))}\r"
                    os.write(master, setup.encode())
                    self.assertTrue(drain_until(ready.exists), transcript.decode(errors="replace"))
                    edited = (b"printf '%s' 'alpha beta gamma" + keys["wordLeft"] + b"X"
                              + keys["wordLeft"] + keys["wordRight"] + b"Y"
                              + keys["lineStart"] + b"builtin " + keys["lineEnd"]
                              + f"Z' > {shlex.quote(str(output))}".encode())
                    os.write(master, edited)
                    drain_until(lambda: False, timeout=0.15)
                    self.assertFalse(output.exists(), "Editing shortcuts must not submit the command")
                    os.write(master, b"\r")
                    self.assertTrue(drain_until(output.exists), transcript.decode(errors="replace"))
                    self.assertEqual(output.read_text(), "alpha beta XgammaYZ")
                finally:
                    os.kill(pid, signal.SIGKILL)
                    os.waitpid(pid, 0)
                    os.close(master)


if __name__ == "__main__":
    unittest.main()
