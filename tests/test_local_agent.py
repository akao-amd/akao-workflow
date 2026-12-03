"""Hermetic regressions for the distributed, standalone callback client."""
import contextlib
import importlib.util
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

PATH = Path(__file__).resolve().parents[1] / "utils/local_agent.py"
spec = importlib.util.spec_from_file_location("local_agent", PATH)
client = importlib.util.module_from_spec(spec)
spec.loader.exec_module(client)


class LocalAgentTests(unittest.TestCase):
    def test_import_needs_only_stdlib(self):
        self.assertTrue(callable(client.Client))

    def test_json_request_keeps_origin_and_multiple_pull_hints(self):
        with patch.object(client, "_request", return_value={"id": "test-job"}) as request:
            client.Client("http://127.0.0.1:1").ask(
                "read both files", who="host/container task session",
                pull=["/one", "/two"],
            )
        self.assertEqual(request.call_args.kwargs["json_body"], {
            "ask": "read both files", "who": "host/container task session", "pull": ["/one", "/two"],
        })

    def test_multipart_keeps_both_files_and_pull_hints(self):
        with tempfile.TemporaryDirectory() as td:
            one, two = Path(td) / "one.txt", Path(td) / "two.txt"
            one.write_text("ONE")
            two.write_text("TWO")
            with patch.object(client, "_request", return_value={"id": "test-job"}) as request:
                client.Client("http://127.0.0.1:1").ask(
                    "read both", who="origin", pull=["/one", "/two"], files=[one, two]
                )
            body = request.call_args.kwargs["data"]
            for value in (b'filename="one.txt"', b'filename="two.txt"', b"ONE", b"TWO", b"/one\n/two", b"origin"):
                self.assertIn(value, body)

    def test_no_wait_returns_id_without_waiting(self):
        with patch.object(client.Client, "ask", return_value={"id": "test-job", "status": "queued"}), patch.object(
            client.Client, "wait_done", side_effect=AssertionError("must not wait")
        ), patch.dict(os.environ, {"SRA_TOKEN": "test-only"}), contextlib.redirect_stdout(io.StringIO()) as out:
            self.assertEqual(client.main(["ask", "--no-wait", "read two attachments"]), 0)
        self.assertEqual(json.loads(out.getvalue())["id"], "test-job")

    def test_pending_is_not_success(self):
        with patch.object(client.Client, "ask", return_value={"id": "test-job", "status": "queued"}), patch.object(
            client.Client, "wait_done", return_value={"id": "test-job", "status": "queued", "timed_out": True}
        ), patch.dict(os.environ, {"SRA_TOKEN": "test-only"}), contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(client.main(["ask", "--timeout", "0", "test"]), 2)

    def test_private_token_file_and_env_precedence(self):
        with tempfile.TemporaryDirectory() as td:
            token = Path(td) / "token"
            token.write_text("test-only\n")
            with patch.dict(os.environ, {"SRA_TOKEN": "", "SRA_TOKEN_FILE": str(token)}):
                self.assertEqual(client.load_token(), "test-only")
            with patch.dict(os.environ, {"SRA_TOKEN": "override", "SRA_TOKEN_FILE": str(token)}):
                self.assertEqual(client.load_token(), "override")

    def test_newline_mcp_stdio_is_standalone(self):
        messages = [
            {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2024-11-05"}},
            {"jsonrpc": "2.0", "method": "notifications/initialized"},
            {"jsonrpc": "2.0", "id": 2, "method": "tools/list"},
        ]
        proc = subprocess.run(
            [sys.executable, "-I", str(PATH), "mcp"],
            input=("\n".join(json.dumps(m) for m in messages) + "\n").encode(),
            capture_output=True, timeout=10,
            env={**os.environ, "SRA_TOKEN": "test-only"},
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        replies = [json.loads(line) for line in proc.stdout.splitlines()]
        tools = replies[-1]["result"]["tools"]
        self.assertEqual({t["name"] for t in tools},
                         {"ask_local_agent", "local_agent_status", "local_agent_health"})


if __name__ == "__main__":
    unittest.main()
