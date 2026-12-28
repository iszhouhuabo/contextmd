"""Real STDIO/Git smoke with production default 30-second debounce, synthetic data."""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile
import time

p = argparse.ArgumentParser()
p.add_argument("--mcp", type=Path, required=True)
p.add_argument("--git", type=Path, required=True)
args = p.parse_args()
mcp, git = args.mcp.resolve(), args.git.resolve()
with tempfile.TemporaryDirectory() as directory:
    base = Path(directory)
    root = base / "知识库"
    root.mkdir()
    config = base / "config.json"
    config.write_text(json.dumps({"state_dir": str(base / "state"), "workspaces": [
        {"id": "demo", "root": str(root), "git": {"mode": "auto", "executable": str(git), "initialize": True}}
    ]}), encoding="utf-8")
    cli = subprocess.Popen([str(mcp), "--config", str(config)], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                           text=True, encoding="utf-8")
    try:
        def request(i, method, params):
            cli.stdin.write(json.dumps({"jsonrpc": "2.0", "id": i, "method": method, "params": params}) + "\n")
            cli.stdin.flush()
            result = json.loads(cli.stdout.readline())
            assert result["id"] == i, result
            return result["result"]
        request(1, "initialize", {"protocolVersion": "2025-11-25", "capabilities": {},
                                   "clientInfo": {"name": "git-smoke", "version": "1"}})
        cli.stdin.write('{"jsonrpc":"2.0","method":"notifications/initialized"}\n')
        cli.stdin.flush()
        result = request(2, "tools/call", {"name": "write", "arguments": {"workspace": "demo",
                          "path": "需求.md", "content": "合成文档"}})
        assert not result["isError"], result
        start = time.monotonic()
        deadline = start + 45
        while time.monotonic() < deadline:
            out = subprocess.run([str(git), "-C", str(root), "log", "--format=%H"], capture_output=True, text=True)
            if out.returncode == 0 and out.stdout.strip():
                elapsed = time.monotonic() - start
                assert elapsed >= 29, elapsed
                assert out.stdout.count("\n") == 1
                print(f"Default debounce: first Git commit observed {elapsed:.2f}s after MCP write; one local commit.", flush=True)
                assert subprocess.check_output([str(git), "-C", str(root), "show", "HEAD:需求.md"]).decode() == "合成文档"
                break
            time.sleep(.25)
        else:
            raise AssertionError("no Git commit within 45s")
    finally:
        cli.stdin.close()
        cli.wait(timeout=10)
