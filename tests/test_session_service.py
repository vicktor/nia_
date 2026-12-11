#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Real PTYs and C ABI, isolated from the installed app and its database.

cargo build --lib --bin nia-session-service
python3 -m unittest discover -s tests -p test_session_service.py -v
"""
import base64
import hashlib
import json
import os
from pathlib import Path
import shutil
import socket
import struct
import subprocess
import tempfile
import time
import unittest

ROOT = Path(__file__).resolve().parents[1]
BUILD = Path(os.environ.get("NIA_TEST_BUILD", ROOT / "target/debug"))


class Client:
    def __init__(self, path):
        self.socket = socket.socket(socket.AF_UNIX)
        self.socket.settimeout(8)
        self.socket.connect(str(path))
        assert self.call("hello", 1) == struct.pack("<I", 1)

    def close(self):
        self.socket.close()

    def read(self, size):
        result = b""
        while len(result) < size:
            data = self.socket.recv(size - len(result))
            if not data:
                raise EOFError("service disconnected")
            result += data
        return result

    def call(self, method, *args):
        request = json.dumps({"method": method, "args": args}).encode()
        self.socket.sendall(struct.pack("<I", len(request)) + request)
        size = struct.unpack("<I", self.read(4))[0]
        assert size <= 64 * 1024 * 1024
        response = self.read(size)
        error_size = struct.unpack("<I", response[:4])[0]
        error = response[4:4 + error_size].decode()
        if error:
            raise RuntimeError(error)
        return response[4 + error_size:]

    def send(self, session, command):
        return self.call("nia_send", session, list(command.encode()))

    def screen(self, session):
        return json.loads(self.call("nia_screen", session))

    def text(self, session):
        return "\n".join("".join(cell["t"] for cell in row) for row in self.screen(session)["cells"])


class SessionServiceTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="nia-service-test-")
        self.base = Path(self.temp.name)
        self.data = self.base / "data"
        self.data.mkdir()
        self.env = dict(os.environ, NIA_DATA_DIR=str(self.data), HOME=str(self.base),
                        ZDOTDIR=str(self.base), SHELL="/bin/sh", ENV="", PS1="TEST> ",
                        PATH=str(self.base) + ":/usr/bin:/bin", NIA_FFI_RESULT=str(self.base / "ffi-result"), NIA_TEST_RESUMED=str(self.base / "resumed"))
        digest = hashlib.sha256(str(self.data).encode()).hexdigest()[:16]
        self.socket_path = Path(f"/tmp/nia-{os.getuid()}-{digest}/core.sock")
        self.clients = []
        self.sessions = []
        self.spawned_pid = None
        self.service = subprocess.Popen([str(BUILD / "nia-session-service")], env=self.env,
                                        cwd=self.base, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
        self.addCleanup(self.cleanup)
        self.wait(lambda: self.socket_path.exists())

    def cleanup(self):
        for client in self.clients:
            client.close()
        # Close only terminals created in this test's unique data directory.
        if self.service.poll() is None:
            client = Client(self.socket_path)
            for name in self.sessions:
                try:
                    self.wait(lambda: self.archive(client, name))
                except Exception:
                    pass
            client.close()
            self.service.terminate()
        self.service.communicate(timeout=10)
        if self.spawned_pid:
            try:
                os.kill(self.spawned_pid, 15)
                self.wait(lambda: not self.process_alive(self.spawned_pid))
            except ProcessLookupError:
                pass
        shutil.rmtree(self.socket_path.parent, ignore_errors=True)
        self.temp.cleanup()

    @staticmethod
    def archive(client, name):
        try:
            client.call("nia_archive_session", name)
            return True
        except RuntimeError as error:
            if "another nia_ instance" in str(error):
                return False
            raise

    def wait(self, predicate):
        deadline = time.monotonic() + 8
        while time.monotonic() < deadline:
            result = predicate()
            if result:
                return result
            time.sleep(0.025)
        self.fail("Timed out waiting for isolated session service")

    def client(self):
        client = Client(self.socket_path)
        self.clients.append(client)
        return client

    def create(self, client, name):
        self.sessions.append(name)
        self.assertEqual(client.call("nia_create_session", name), b"\0" * 4)
        self.wait(lambda: "TEST>" in client.text(name))

    def test_find_counts_styles_navigation_isolation_and_live_output(self):
        client = self.client()
        self.create(client, "find-left")
        self.create(client, "find-right")
        client.send("find-left", "stty -echo\n")
        client.send("find-right", "stty -echo\n")
        time.sleep(0.1)
        client.send("find-left", "printf '\\033[31mneedle needle\\033[0m\\n'; i=0; while [ $i -lt 100 ]; do echo filler; i=$((i+1)); done; printf 'last NEEDLE\\n'\n")
        self.wait(lambda: "last NEEDLE" in client.text("find-left"))

        ready = {}
        def find(session, action, **args):
            value = json.loads(client.call("nia_find", session, json.dumps(dict(action=action, **args))))
            if action != "poll" and "screen" in value:
                ready[session] = value
            return value

        def completed(session):
            value = ready.pop(session, None) or find(session, "poll")
            self.assertNotIn("error", value)
            return value if "screen" in value else None

        before = client.screen("find-left")
        find("find-left", "start", query="NeEdLe")
        result = self.wait(lambda: completed("find-left"))
        self.assertEqual((result["total"], result["index"]), (3, 3))
        self.assertEqual(client.screen("find-left"), before, "find cannot move the live viewport")
        find("find-left", "next")
        first = self.wait(lambda: completed("find-left"))
        self.assertEqual(first["index"], 1)
        current = next(span for span in first["highlights"] if span["current"])
        self.assertEqual(first["screen"]["cells"][current["row"]][current["start"]]["fg"], 1)
        find("find-left", "previous")
        self.assertEqual(self.wait(lambda: completed("find-left"))["index"], 3)
        find("find-right", "start", query="needle")
        self.assertEqual(self.wait(lambda: completed("find-right"))["total"], 0)
        stranger = self.client()
        with self.assertRaisesRegex(RuntimeError, "another nia_ instance"):
            stranger.call("nia_find", "find-left", '{"action":"start","query":"needle"}')
        client.send("find-left", "printf 'new needle\\n'\n")
        self.wait(lambda: "new needle" in client.text("find-left"))
        find("find-left", "query", query="needle")
        self.assertEqual(self.wait(lambda: completed("find-left"))["total"], 3, "search snapshot stays stable")
        find("find-left", "start", query="needle")
        self.assertEqual(self.wait(lambda: completed("find-left"))["total"], 4, "refresh includes new output")
        find("find-left", "close")
        self.assertIn("error", find("find-left", "poll"))
        self.assertIn("new needle", client.text("find-left"))
        client.call("nia_release_session", "find-right")
        find("find-right", "close")
        with self.assertRaisesRegex(RuntimeError, "Open this session"):
            find("find-right", "poll")
        stranger.call("nia_open_session", "find-right")
        initial = json.loads(stranger.call("nia_find", "find-right", '{"action":"start","query":"needle"}'))
        find("find-right", "close")  # delayed close cannot cancel the new owner's search
        def stranger_ready():
            value = json.loads(stranger.call("nia_find", "find-right", '{"action":"poll"}'))
            self.assertNotIn("error", value)
            if "screen" in initial:
                return initial
            return value if "screen" in value else None
        self.assertEqual(self.wait(stranger_ready)["total"], 0)

    def test_two_terminals_keep_pid_memory_output_and_styles_across_client_restart(self):
        first = self.client()
        pids = {}
        for name in ["left", "right"]:
            self.create(first, name)
            marker = self.base / f"{name}.pid"
            first.send(name, f"NIA_MEMORY={name}; echo $$ > '{marker}'\n")
            self.wait(marker.exists)
            pids[name] = marker.read_text().strip()
            first.send(name, "sleep 0.2; printf '\\033[31mOFFLINE_%s_ñ\\033[0m\\n' \"$NIA_MEMORY\"\n")
        second = self.client()
        with self.assertRaisesRegex(RuntimeError, "another nia_ instance"):
            second.call("nia_send", "left", [120])
        first.call("nia_release_session", "right")
        second.call("nia_open_session", "right")
        # A stale release from the old UI cannot revoke the new writer.
        first.call("nia_release_session", "right")
        with self.assertRaisesRegex(RuntimeError, "another nia_ instance"):
            first.call("nia_resize", "right", 12, 30)
        first.close()
        time.sleep(0.3)
        for name in pids:
            second.call("nia_open_session", name)
            text = self.wait(lambda: (value if f"OFFLINE_{name}_ñ" in (value := second.text(name)) else None))
            self.assertIn(f"OFFLINE_{name}_ñ", text)
            screen = second.screen(name)
            self.assertTrue(any(cell["fg"] == 1 for row in screen["cells"] for cell in row))
            marker = self.base / f"{name}.resumed"
            second.send(name, f"printf '%s %s' $$ \"$NIA_MEMORY\" > '{marker}'\n")
            self.wait(marker.exists)
            self.assertEqual(marker.read_text(), f"{pids[name]} {name}")
            second.call("nia_resize", name, 32, 96)
            self.assertEqual((second.screen(name)["rows"], second.screen(name)["cols"]), (32, 96))
            snapshot = second.call("nia_screen_snapshot", name, 0)
            self.assertEqual(snapshot[:4], b"NIA1")
        second.call("nia_dismiss_session", "right")
        self.assertTrue(next(s for s in json.loads(second.call("nia_sessions")) if s["id"] == "right")["dismissed"])
        second.call("nia_archive_session", "left")
        self.wait(lambda: not self.process_alive(int(pids["left"])))
        self.assertTrue(self.process_alive(int(pids["right"])))

    @staticmethod
    def process_alive(pid):
        try:
            os.kill(pid, 0)
            return True
        except ProcessLookupError:
            return False

    def test_status_isolated_and_resume_authenticated_by_terminal_and_process(self):
        client = self.client()
        self.create(client, "one")
        self.create(client, "two")
        client.send("one", "printf '\\033]7501;state=blocked:kind=question:msg=UmVzcG9uZGU=\\007'\n")
        def entries():
            return {s["id"]: s for s in json.loads(client.call("nia_sessions"))}
        self.wait(lambda: entries()["one"]["program_status"] is not None)
        self.assertEqual(entries()["one"]["program_status"]["message"], "Responde")
        self.assertIsNone(entries()["two"]["program_status"])
        script = self.base / "report.py"
        # Token stays in the test child environment; never printed or logged.
        script.write_text('''import base64, hashlib, os, sys, time
token = os.environ['OSC7577_TOKEN']
argv = ','.join(base64.b64encode(x.encode()).decode() for x in ['codex', 'resume', 'test-session-1234'])
body = f'pid={os.getpid()}:time={int(time.time())}:argv={argv}'
mac = hashlib.sha256(f'{body}:{token}'.encode()).hexdigest()
sys.stdout.write(f'\\x1b]7577;{body}:mac={mac}\\x07')
sys.stdout.flush()
time.sleep(20)
''')
        import sys
        client.send("one", f"'{sys.executable}' '{script}'\n")
        records = lambda: list(self.data.glob("shells/*/protocol-resume.json"))
        self.wait(lambda: len(records()) == 1)
        record = records()[0]
        self.assertEqual(json.loads(record.read_text())["argv"], ["codex", "resume", "test-session-1234"])
        self.assertEqual(record.stat().st_mode & 0o777, 0o600)
        client.send("one", "\x03")
        self.wait(lambda: not record.exists())

        # A second live report survives service loss and is consumed exactly
        # once on a new PTY. The fake agent records literal argv, not output.
        client.send("one", f"'{sys.executable}' '{script}'\n")
        self.wait(record.exists)
        fake_agent = self.base / "codex"
        fake_agent.write_text('#!/bin/sh\nprintf "%s\\n" "$@" > "$NIA_TEST_RESUMED"\n')
        fake_agent.chmod(0o700)
        client.close()
        self.service.terminate()
        self.service.communicate(timeout=5)
        self.socket_path.unlink(missing_ok=True)
        self.service = subprocess.Popen([str(BUILD / "nia-session-service")], env=self.env,
                                        cwd=self.base, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
        self.wait(self.socket_path.exists)
        client = self.client()
        client.call("nia_open_session", "one")
        resumed = self.base / "resumed"
        self.wait(resumed.exists)
        self.assertEqual(resumed.read_text(), "resume\ntest-session-1234\n")
        self.assertFalse(record.exists())

    def test_duplicate_service_does_not_replace_socket_and_rejects_bad_frames(self):
        inode = self.socket_path.stat().st_ino
        duplicate = subprocess.run([str(BUILD / "nia-session-service")], env=self.env, cwd=self.base,
                                   capture_output=True, timeout=5)
        self.assertEqual(duplicate.returncode, 0)
        self.assertEqual(self.socket_path.stat().st_ino, inode)
        bad = socket.socket(socket.AF_UNIX)
        bad.settimeout(3)
        bad.connect(str(self.socket_path))
        bad.sendall(struct.pack("<I", 8 * 1024 * 1024 + 1))
        self.assertEqual(bad.recv(1), b"")
        bad.close()
        self.client().call("nia_sessions")

    def ffi_program(self):
        executable = self.base / "ffi-test"
        subprocess.run(["cc", "-Wall", "-Wextra", "-Werror", "-I", str(ROOT / "native/include"),
                        str(ROOT / "tests/session_service_ffi.c"), "-L", str(BUILD),
                        "-lnia_core", f"-Wl,-rpath,{BUILD}", "-o", str(executable)], check=True,
                       capture_output=True)
        return executable

    def test_native_c_abi_reconnects_to_the_same_service(self):
        executable = self.ffi_program()
        (self.base / "nia-session-service").symlink_to(BUILD / "nia-session-service")
        self.sessions.append("ffi")
        result = subprocess.run([str(executable)], env=dict(self.env, NIA_FFI_RESULT=str(self.base / "ffi-result")),
                                cwd=self.base, capture_output=True, timeout=15)
        self.assertEqual(result.returncode, 0, result.stderr.decode())
        self.assertIn(b"PASS service C ABI", result.stdout)

    def test_find_with_a_running_v0818_service(self):
        legacy = os.environ.get("NIA_TEST_LEGACY_SERVICE")
        if not legacy:
            self.skipTest("Set NIA_TEST_LEGACY_SERVICE to the bundled v0.8.18 helper")
        self.service.terminate()
        self.service.communicate(timeout=5)
        self.socket_path.unlink(missing_ok=True)
        self.service = subprocess.Popen([legacy], env=self.env, cwd=self.base,
                                        stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
        self.wait(self.socket_path.exists)
        legacy_client = self.client()
        with self.assertRaisesRegex(RuntimeError, "^Unknown session service method$"):
            legacy_client.call("nia_find", "ffi", '{"action":"poll"}')
        # The C client reconnects after creating a shell with a memory-only
        # variable, searches the existing output, and keeps using that shell.
        self.test_native_c_abi_reconnects_to_the_same_service()
        self.assertIsNone(self.service.poll())
        self.assertTrue(any(s["id"] == "ffi" and s["closed"]
                            for s in json.loads(legacy_client.call("nia_sessions"))))

    def test_app_starts_detached_service_which_outlives_the_app_process(self):
        executable = self.ffi_program()
        self.service.terminate()
        self.service.communicate(timeout=5)
        self.socket_path.unlink(missing_ok=True)
        import shlex
        pid_file = self.base / "helper.pid"
        helper = self.base / "nia-session-service"
        helper.write_text("#!/bin/sh\necho $$ > " + shlex.quote(str(pid_file)) + "\nexec "
                          + shlex.quote(str(BUILD / "nia-session-service")) + "\n")
        helper.chmod(0o700)
        try:
            result = subprocess.run([str(executable)], env=self.env, cwd=self.base,
                                    capture_output=True, timeout=15)
        finally:
            if pid_file.exists():
                self.spawned_pid = int(pid_file.read_text())
        self.assertEqual(result.returncode, 0, result.stderr.decode())
        self.assertIsNotNone(self.spawned_pid)
        self.assertTrue(self.process_alive(self.spawned_pid))
        entries = json.loads(self.client().call("nia_sessions"))
        self.assertTrue(next(s for s in entries if s["id"] == "ffi")["closed"])


if __name__ == "__main__":
    unittest.main()
