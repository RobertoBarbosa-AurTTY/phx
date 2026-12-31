#!/usr/bin/env python3
"""A stand-in for `grok agent stdio`: just enough of ACP for phx to open a session and get one answer per message.
What it gets is appended to $FAKE_LOG, and the session's file is where phx looks for one it can resume."""
import json
import os
import sys
import uuid


def log(entry):
    with open(os.environ["FAKE_LOG"], "a") as f:
        f.write(json.dumps(entry) + "\n")


if "stdio" not in sys.argv:
    sys.exit(0)
for line in sys.stdin:
    m = json.loads(line)
    method, params, result = m.get("method"), m.get("params", {}), {}
    if "id" not in m:
        continue
    if method in ("session/new", "session/resume"):
        log({"grok": method, "servers": [s["name"] for s in params["mcpServers"]]})
    if method == "session/new":
        result = {"sessionId": str(uuid.uuid4())}
        folder = os.path.join(os.path.expanduser("~"), ".grok", "sessions", "work", result["sessionId"])
        os.makedirs(folder)
        open(os.path.join(folder, "chat_history.jsonl"), "w").close()
    if method == "session/prompt":
        log({"grok_user": " ".join(p.get("text", "") for p in params["prompt"])})
        update = {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "grok answers"}}
        note = {"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": params["sessionId"], "update": update}}
        print(json.dumps(note), flush=True)
        result = {"stopReason": "end_turn"}
    print(json.dumps({"jsonrpc": "2.0", "id": m["id"], "result": result}), flush=True)
