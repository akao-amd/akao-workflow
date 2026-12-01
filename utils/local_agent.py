#!/usr/bin/env python3
"""Talk to a local serving agent reverse-tunnelled onto this box.

Standalone: Python 3.10+, stdlib only. Keep in sync with
nocopy/serve_remote_agent/remote/local_agent.py.

  export SRA_URL=http://127.0.0.1:5566
  export SRA_TOKEN=<token>
  python3 local_agent.py ping
  python3 local_agent.py ask --file a.md --file b.xlsx "put these on the two shared folders …"
  python3 local_agent.py mcp
"""

from __future__ import annotations

import argparse
import json
import os
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path
from typing import Any

DEFAULT_URL = "http://127.0.0.1:5566"


class HttpError(RuntimeError):
    def __init__(self, code: int, body: str):
        super().__init__(f"HTTP {code}: {body}")
        self.code = code
        self.body = body


def _request(
    method: str,
    url: str,
    token: str = "",
    json_body: Any = None,
    data: bytes | None = None,
    headers: dict[str, str] | None = None,
    timeout: float = 60.0,
) -> Any:
    hdrs = dict(headers or {})
    if token:
        hdrs["Authorization"] = f"Bearer {token}"
    body: bytes | None = data
    if json_body is not None:
        body = json.dumps(json_body).encode("utf-8")
        hdrs.setdefault("Content-Type", "application/json")
    req = urllib.request.Request(url, data=body, method=method, headers=hdrs)
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            raw = resp.read()
            return json.loads(raw.decode("utf-8")) if raw else {}
    except urllib.error.HTTPError as e:
        err = e.read().decode("utf-8", "replace")[:1000]
        raise HttpError(e.code, err) from None


def _multipart(fields: dict[str, str], files: list[tuple[str, str, bytes]]) -> tuple[str, bytes]:
    boundary = "----sra" + os.urandom(8).hex()
    chunks: list[bytes] = []
    for name, value in fields.items():
        chunks.append(f"--{boundary}\r\n".encode())
        chunks.append(f'Content-Disposition: form-data; name="{name}"\r\n\r\n'.encode())
        chunks.append(value.encode("utf-8") + b"\r\n")
    for field, filename, blob in files:
        chunks.append(f"--{boundary}\r\n".encode())
        chunks.append(
            f'Content-Disposition: form-data; name="{field}"; filename="{filename}"\r\n'.encode()
        )
        chunks.append(b"Content-Type: application/octet-stream\r\n\r\n")
        chunks.append(blob + b"\r\n")
    chunks.append(f"--{boundary}--\r\n".encode())
    return f"multipart/form-data; boundary={boundary}", b"".join(chunks)


class Client:
    def __init__(self, url: str, token: str = "", timeout: float = 60.0):
        self.url = url.rstrip("/")
        self.token = token
        self.timeout = timeout

    def health(self) -> dict[str, Any]:
        return _request("GET", f"{self.url}/health", timeout=min(10.0, self.timeout))

    def ask(self, text: str, who: str = "", pull: list[str] | None = None, files: list[Path] | None = None) -> dict[str, Any]:
        files = files or []
        if files:
            fields = {"ask": text, "who": who}
            if pull:
                fields["pull"] = "\n".join(pull)
            parts = [("file", p.name, p.read_bytes()) for p in files]
            ctype, body = _multipart(fields, parts)
            return _request(
                "POST",
                f"{self.url}/v1/ask",
                token=self.token,
                data=body,
                headers={"Content-Type": ctype},
                timeout=self.timeout,
            )
        return _request(
            "POST",
            f"{self.url}/v1/ask",
            token=self.token,
            json_body={"ask": text, "who": who, "pull": pull or []},
            timeout=self.timeout,
        )

    def job(self, job_id: str, wait: float = 0.0, since: str | None = None) -> dict[str, Any]:
        q: dict[str, str] = {}
        if wait:
            q["wait"] = str(wait)
        if since:
            q["since"] = since
        suffix = ("?" + urllib.parse.urlencode(q)) if q else ""
        return _request(
            "GET",
            f"{self.url}/v1/jobs/{job_id}{suffix}",
            token=self.token,
            timeout=self.timeout + (wait or 0),
        )

    def wait_done(self, job_id: str, timeout: float = 3600.0) -> dict[str, Any]:
        deadline = time.time() + timeout
        doc = self.job(job_id)
        while doc.get("status") not in ("ok", "fail"):
            remaining = deadline - time.time()
            if remaining <= 0:
                return doc
            doc = self.job(job_id, wait=min(30.0, remaining), since=doc.get("status"))
        return doc


TOOLS = [
    {
        "name": "ask_local_agent",
        "description": (
            "Ask the local serving agent on the personal machine to do a favour. "
            "The ask is ordinary language. Attach local file paths if the agent "
            "will need their bytes. Several files and several destinations belong "
            "in the same sentence; this tool does not interpret them."
        ),
        "inputSchema": {
            "type": "object",
            "properties": {
                "ask": {"type": "string"},
                "who": {"type": "string"},
                "files": {"type": "array", "items": {"type": "string"}},
                "pull": {"type": "array", "items": {"type": "string"}},
                "wait": {"type": "boolean", "default": True},
            },
            "required": ["ask"],
        },
    },
    {
        "name": "local_agent_status",
        "description": "Read one job's status, progress, and result.",
        "inputSchema": {
            "type": "object",
            "properties": {"id": {"type": "string"}},
            "required": ["id"],
        },
    },
    {
        "name": "local_agent_health",
        "description": "Check that the reverse-tunnelled mailbox answers.",
        "inputSchema": {"type": "object", "properties": {}},
    },
]


def _mcp_read() -> dict[str, Any] | None:
    headers: dict[str, str] = {}
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        if line in (b"\r\n", b"\n"):
            break
        k, _, v = line.decode("utf-8", "replace").partition(":")
        headers[k.strip().lower()] = v.strip()
    n = int(headers.get("content-length") or "0")
    if n <= 0:
        return None
    return json.loads(sys.stdin.buffer.read(n).decode("utf-8"))


def _mcp_write(msg: dict[str, Any]) -> None:
    raw = json.dumps(msg, ensure_ascii=False).encode("utf-8")
    sys.stdout.buffer.write(f"Content-Length: {len(raw)}\r\n\r\n".encode("ascii"))
    sys.stdout.buffer.write(raw)
    sys.stdout.buffer.flush()


def mcp_loop(client: Client) -> int:
    while True:
        msg = _mcp_read()
        if msg is None:
            return 0
        method = msg.get("method")
        req_id = msg.get("id")
        if method == "initialize":
            _mcp_write(
                {
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "result": {
                        "protocolVersion": "2024-11-05",
                        "capabilities": {"tools": {}},
                        "serverInfo": {"name": "local-agent", "version": "0.1.0"},
                    },
                }
            )
            continue
        if method == "notifications/initialized" or req_id is None:
            continue
        if method == "tools/list":
            _mcp_write({"jsonrpc": "2.0", "id": req_id, "result": {"tools": TOOLS}})
            continue
        if method == "ping":
            _mcp_write({"jsonrpc": "2.0", "id": req_id, "result": {}})
            continue
        if method == "tools/call":
            params = msg.get("params") or {}
            name = params.get("name")
            args = params.get("arguments") or {}
            try:
                if name == "local_agent_health":
                    data = client.health()
                elif name == "local_agent_status":
                    data = client.job(str(args["id"]))
                elif name == "ask_local_agent":
                    files = [Path(p) for p in (args.get("files") or [])]
                    posted = client.ask(
                        str(args["ask"]),
                        who=str(args.get("who") or ""),
                        pull=[str(p) for p in (args.get("pull") or [])],
                        files=files,
                    )
                    data = client.wait_done(posted["id"]) if args.get("wait", True) else posted
                else:
                    raise ValueError(f"unknown tool {name}")
                text = json.dumps(data, ensure_ascii=False, indent=2)
                _mcp_write(
                    {
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": {"content": [{"type": "text", "text": text}]},
                    }
                )
            except Exception as e:
                _mcp_write(
                    {
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "error": {"code": -32000, "message": str(e)},
                    }
                )
            continue
        _mcp_write(
            {
                "jsonrpc": "2.0",
                "id": req_id,
                "error": {"code": -32601, "message": f"unknown method {method}"},
            }
        )


def main(argv: list[str] | None = None) -> int:
    p = argparse.ArgumentParser(description="Ask the reverse-tunnelled local agent.")
    p.add_argument("--url", default=os.environ.get("SRA_URL") or DEFAULT_URL)
    p.add_argument("--token", default=os.environ.get("SRA_TOKEN") or "")
    sub = p.add_subparsers(dest="cmd", required=True)
    sub.add_parser("ping")
    ask = sub.add_parser("ask")
    ask.add_argument("text")
    ask.add_argument("--who", default="")
    ask.add_argument("--file", action="append", dest="files", default=[])
    ask.add_argument("--pull", action="append", dest="pull", default=[])
    ask.add_argument("--no-wait", action="store_true")
    job = sub.add_parser("job")
    job.add_argument("id")
    job.add_argument("--wait", type=float, default=0)
    sub.add_parser("mcp")
    args = p.parse_args(argv)
    client = Client(args.url, token=args.token, timeout=120.0)
    if args.cmd == "ping":
        print(json.dumps(client.health(), indent=2, ensure_ascii=False))
        return 0
    if args.cmd == "job":
        print(json.dumps(client.job(args.id, wait=args.wait), indent=2, ensure_ascii=False))
        return 0
    if args.cmd == "ask":
        files = [Path(f) for f in args.files]
        posted = client.ask(args.text, who=args.who, pull=args.pull, files=files)
        doc = posted if args.no_wait else client.wait_done(posted["id"])
        print(json.dumps(doc, indent=2, ensure_ascii=False))
        return 0 if doc.get("status") != "fail" else 1
    if args.cmd == "mcp":
        return mcp_loop(client)
    p.error(f"unknown {args.cmd}")
    return 2


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except HttpError as e:
        print(e, file=sys.stderr)
        raise SystemExit(1)
    except KeyboardInterrupt:
        raise SystemExit(130)
