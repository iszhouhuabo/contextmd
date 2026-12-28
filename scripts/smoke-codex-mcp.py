#!/usr/bin/env python3
"""Native Codex app-server MCP transport smoke, no model or external auth."""
import json
import os
from pathlib import Path
import queue
import shutil
import subprocess
import sys
import tempfile
import threading
import time

os.umask(0o077)
codex = shutil.which("codex")
if not codex:
    raise SystemExit("Codex CLI unavailable")
mcp = Path(sys.argv[1]).resolve()
assert mcp.is_file()

with tempfile.TemporaryDirectory(prefix="contextmd-codex-") as tmp:
    base = Path(tmp)
    home = base / "home"
    codex_home = home / ".codex"
    codex_home.mkdir(parents=True)
    root = base / "知识空间"
    root.mkdir()
    config = base / "registry.json"
    config.write_text(json.dumps({"state_dir": str(base / "state"), "workspaces": [{"id": "demo", "root": str(root)}]}, ensure_ascii=False))
    (codex_home / "config.toml").write_text(
        '[analytics]\nenabled = false\n[mcp_servers.contextmd]\ncommand = ' + json.dumps(str(mcp)) +
        '\nargs = ["--config", ' + json.dumps(str(config)) + ']\nrequired = true\n'
    )
    # Do not inherit authentication, provider, or personal Codex configuration.
    runtime = base / "runtime"
    runtime.mkdir(mode=0o700)
    env = {"XDG_RUNTIME_DIR": str(runtime), "PATH": os.environ.get("PATH", ""), "HOME": str(home), "CODEX_HOME": str(codex_home), "TMPDIR": str(base), "LANG": "C.UTF-8"}
    proc = subprocess.Popen([codex, "app-server", "--listen", "stdio://"], stdin=subprocess.PIPE,
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=env, cwd=base)
    events = queue.Queue()
    def collect(stream, target):
        for line in stream:
            target(line)
    threading.Thread(target=collect, args=(proc.stdout, events.put), daemon=True).start()
    threading.Thread(target=collect, args=(proc.stderr, lambda _: None), daemon=True).start()
    request_id = 0

    def rpc(method, params):
        global request_id
        request_id += 1
        proc.stdin.write(json.dumps({"jsonrpc": "2.0", "id": request_id, "method": method, "params": params}) + "\n")
        proc.stdin.flush()
        deadline = time.monotonic() + 50
        while time.monotonic() < deadline:
            msg = json.loads(events.get(timeout=max(0.1, deadline - time.monotonic())))
            if msg.get("id") == request_id:
                if "error" in msg:
                    raise RuntimeError(f"{method}: {msg['error']}")
                return msg["result"]
        raise TimeoutError(method)

    try:
        init = rpc("initialize", {"clientInfo": {"name": "contextmd-smoke", "version": "1.0.0"}, "capabilities": {"experimentalApi": True}})
        print("initialize: native Codex app-server")
        proc.stdin.write(json.dumps({"jsonrpc": "2.0", "method": "initialized"}) + "\n")
        proc.stdin.flush()
        status = rpc("mcpServerStatus/list", {"serverName": "contextmd"})
        server = next(s for s in status["data"] if s["name"] == "contextmd")
        expected = {"list_workspaces", "list_documents", "search", "read", "write", "patch", "append"}
        assert set(server["tools"]) == expected, server["tools"].keys()
        print("MCP native discovery:", sorted(server["tools"]))
        thread = rpc("thread/start", {"cwd": str(base), "ephemeral": True, "approvalPolicy": "never", "sandbox": "read-only"})["thread"]["id"]
        def call(tool, args):
            response = rpc("mcpServer/tool/call", {"threadId": thread, "server": "contextmd", "tool": tool, "arguments": args})
            assert not response.get("isError"), response
            return response.get("structuredContent") or json.loads(response["content"][0]["text"])
        assert call("list_workspaces", {})["workspaces"] == ["demo"]
        call("write", {"workspace": "demo", "path": "决策.md", "content": "# 方案\n保留配置"})
        assert (root/"决策.md").read_text() == "# 方案\n保留配置"
        doc = call("read", {"workspace":"demo","path":"决策.md"})
        assert doc["content"] == "# 方案\n保留配置"
        rev = doc["revision"]
        call("patch", {"workspace":"demo","path":"决策.md","expected_revision":rev,"old":"保留配置","new":"保留新配置"})
        doc = call("read", {"workspace":"demo","path":"决策.md"})
        call("append", {"workspace":"demo","path":"决策.md","expected_revision":doc["revision"],"content":"\n测试记录"})
        assert call("search", {"workspace":"demo","query":"测试记录"})["hits"][0]["path"] == "决策.md"
        assert call("list_documents", {"workspace":"demo"})["paths"] == ["决策.md"]
        assert (root/"决策.md").read_text() == "# 方案\n保留新配置\n测试记录"
        print("all seven ContextMD tools called by actual Codex app-server; exact on-disk bytes verified")
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()
