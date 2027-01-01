#!/usr/bin/env python3
"""A stand-in for `claude` in the end-to-end tests: speaks just enough stream-json for phx.

Each user message gets one streamed answer. Markers in the message pick the behaviour:
  #slow     stream for about 3 s
  #forever  stream until phx interrupts (esc)
  #perm     ask permission for a Bash call first, then answer "allowed" or "denied"
  #push     the same, for a git push
  #steps    work for about 1 s, then take in what was sent meanwhile, as the real CLI does between two steps
A user message sent during a turn waits; cancel_async_message drops it.
  #team     start two agents in the background: one ends in the turn, the other goes on after it
  #endteam  that other one ends
  #poke     send a message to that other one, which starts it again if phx lets it
What phx sends to go on with agents that were cut short is obeyed: a message to each of them.
  #plan     two tasks, the second waits for the first; an agent for the second is tried before and after the first is done
  #work     does what the test wrote in ~/turns.json: calls, files, tasks and words, one entry for each turn; and so does what
            phx sends back from the check of a work
  #hand     hand code to DeepSeek, which asks permission first
  #code     the answer has a block of code
Everything phx sends (argv, user messages, control messages) is appended to $FAKE_LOG as JSON
lines, and each turn is written to the session transcript under $HOME/.claude/projects like the
real CLI does, usage included, so phx can reopen it.
A question by itself (`claude -p --output-format json`) always gets the same answer.
Any other call that is not a stream-json session (claude --version, claude -p /usage) exits at once.
"""
import json
import os
import queue
import re
import sys
import threading
import time
import uuid

def next_of(name):
    """What the test wrote for this call, in ~/<name>.json: a list, used from the first on."""
    path = os.path.join(os.path.expanduser("~"), name + ".json")
    with open(path) as f:
        first, *rest = json.load(f)
    with open(path, "w") as f:
        json.dump(rest, f)
    return first


if "--json-schema" in sys.argv:
    with open(os.environ["FAKE_LOG"], "a") as f:
        f.write(json.dumps({"review": sys.stdin.read(), "argv_review": sys.argv[1:]}) + "\n")
    answer = next_of("reviews")
    time.sleep(answer.pop("sleep", 0))
    print(json.dumps({"is_error": False, "structured_output": answer, "usage": {"input_tokens": 7, "output_tokens": 3}}))
    sys.exit(0)
if "--no-session-persistence" in sys.argv and "json" in sys.argv:
    print(json.dumps({"result": "RESPOSTA: quinta", "total_cost_usd": 0.001}))
if "--input-format" not in sys.argv:
    sys.exit(0)

LOG = os.environ.get("FAKE_LOG")
argv = sys.argv[1:]
sid = argv[argv.index("--resume") + 1] if "--resume" in argv else str(uuid.uuid4())
transcript_dir = os.path.join(os.path.expanduser("~"), ".claude", "projects", re.sub(r"[^a-zA-Z0-9]", "-", os.getcwd()))
os.makedirs(transcript_dir, exist_ok=True)
transcript = os.path.join(transcript_dir, sid + ".jsonl")


def log(entry):
    if LOG:
        with open(LOG, "a") as f:
            f.write(json.dumps(entry) + "\n")


def out(obj):
    sys.stdout.write(json.dumps(obj) + "\n")
    sys.stdout.flush()


# A resumed session goes on from its last record, like the real one.
last_uuid = None
if os.path.exists(transcript):
    with open(transcript) as f:
        for line in f:
            last_uuid = json.loads(line).get("uuid", last_uuid)


def record(obj):
    global last_uuid
    obj = {"uuid": str(uuid.uuid4()), **obj, "parentUuid": last_uuid}
    last_uuid = obj["uuid"]
    with open(transcript, "a") as f:
        f.write(json.dumps(obj) + "\n")


def text_of(content):
    if isinstance(content, str):
        return content
    return " ".join(p.get("text", "") for p in content if isinstance(p, dict) and p.get("type") == "text")


log({"argv": argv, "session": sid})

inbox = queue.Queue()


def reader():
    for line in sys.stdin:
        try:
            inbox.put(json.loads(line))
        except ValueError:
            pass
    inbox.put(None)


threading.Thread(target=reader, daemon=True).start()

busy = False
pending = []  # user messages that arrived during a turn, not taken in yet
turn = 0


def poll():
    """Control messages that arrived while streaming; user messages are kept for later."""
    got = []
    while True:
        try:
            m = inbox.get_nowait()
        except queue.Empty:
            return got
        if m is None:
            sys.exit(0)
        if m.get("type") == "user":
            log({"user_while_busy": text_of(m["message"]["content"])})
            pending.append(m)
        elif m.get("request", {}).get("subtype") == "cancel_async_message":
            cancel(m)
        else:
            got.append(m)


def replay(m):
    out({"type": "user", "isReplay": True, "uuid": m.get("uuid"), "message": m["message"]})


def cancel(m):
    wanted = m["request"]["message_uuid"]
    found = any(p.get("uuid") == wanted for p in pending)
    pending[:] = [p for p in pending if p.get("uuid") != wanted]
    log({"cancel": found})
    out({"type": "control_response", "response": {"subtype": "success", "request_id": m.get("request_id"), "response": {"cancelled": found, "message_uuid": wanted}}})


def interrupted(msgs):
    for m in msgs:
        if m.get("type") == "control_request" and m.get("request", {}).get("subtype") == "interrupt":
            log({"control": "interrupt"})
            out({"type": "control_response", "response": {"subtype": "success", "request_id": m.get("request_id")}})
            return True
    return False


def finish(text, is_error=False):
    global turn
    turn += 1
    usage = {"input_tokens": 10, "cache_read_input_tokens": 5000 * turn, "cache_creation_input_tokens": 100, "output_tokens": 50}
    mid = str(uuid.uuid4())
    if text:
        out({"type": "assistant", "message": {"id": mid, "content": [{"type": "text", "text": text}], "usage": usage}})
        record({"type": "assistant", "sessionId": sid, "message": {"id": mid, "role": "assistant", "content": [{"type": "text", "text": text}], "usage": usage}})
    out({
        "type": "result",
        "subtype": "error_during_execution" if is_error else "success",
        "session_id": sid,
        "is_error": is_error,
        "result": "" if is_error else text,
        "usage": usage,
    })


def stream(words, forever=False):
    """Streams text deltas; False if phx interrupted it."""
    mid = str(uuid.uuid4())
    out({"type": "stream_event", "event": {"type": "message_start", "message": {"id": mid, "usage": {"input_tokens": 10}}}})
    out({"type": "stream_event", "event": {"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}}})
    i = 0
    while forever or i < words:
        out({"type": "stream_event", "event": {"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": "word%d " % i}}})
        i += 1
        time.sleep(0.01)
        if interrupted(poll()):
            return False
    return True


def ask_permission(command="ls", tool="Bash", given=None):
    given = given or {"command": command}
    tool_id = "toolu_" + uuid.uuid4().hex[:12]
    out({"type": "assistant", "message": {"id": str(uuid.uuid4()), "content": [{"type": "tool_use", "id": tool_id, "name": tool, "input": given}]}})
    req = str(uuid.uuid4())
    out({"type": "control_request", "request_id": req, "request": {"subtype": "can_use_tool", "tool_name": tool, "tool_use_id": tool_id, "input": given}})
    while True:
        for m in poll():
            if m.get("type") == "control_response":
                decision = m.get("response", {}).get("response", {}).get("behavior")
                log({"permission": decision})
                out({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": tool_id, "content": "file.txt", "is_error": decision != "allow"}]}})
                return decision
            if interrupted([m]):
                return None
        time.sleep(0.02)


def run_turn(msg):
    text = text_of(msg["message"]["content"])
    log({"user": text})
    record({"type": "user", "sessionId": sid, **({"uuid": msg["uuid"]} if msg.get("uuid") else {}), "message": {"role": "user", "content": text}})
    out({"type": "system", "subtype": "init", "session_id": sid, "model": "fake", "mcp_servers": [], "slash_commands": [], "agents": ["developer", "Explore"]})
    # The marks of a conversation phx took along are not of this message.
    text = re.sub(r"<(previous-conversation|conversation)>.*?</\1>\s*", "", text, flags=re.S)
    if "#team" in text:
        for name, doing in (("reader", "Reading a.txt"), ("tester", "Running tests")):
            task = {"type": "system", "task_id": name, "tool_use_id": "toolu_" + name}
            out({**task, "subtype": "task_started", "task_type": "local_agent", "subagent_type": name, "description": "work of " + name, "is_backgrounded": True})
            out({**task, "subtype": "task_progress", "description": doing, "last_tool_name": "Read", "usage": {"tool_uses": 1}})
            kept = os.path.join(transcript_dir, sid, "subagents")
            os.makedirs(kept, exist_ok=True)
            open(os.path.join(kept, "agent-%s.jsonl" % name), "w").close()
    if "#team" in text or "#endteam" in text:
        done = "reader" if "#team" in text else "tester"
        out({"type": "system", "subtype": "task_notification", "task_id": done, "status": "completed", "summary": "report of " + done})
    if text.startswith("[phx · resume agents]") or "#poke" in text:
        said = []
        for name in re.findall(r'^- to: "([^"]+)"', text, flags=re.M) or ["tester"]:
            decision = ask_permission(tool="SendMessage", given={"to": name, "message": "go on"})
            if decision == "allow":
                # The real one may not say again who it is.
                out({"type": "system", "subtype": "task_started", "task_id": name, "task_type": "local_agent", "is_backgrounded": True})
            said.append("%s %s" % (name, decision))
        return finish("went on: " + ", ".join(said))
    if "#plan" in text:
        def use(name, given, answer):
            tool_id = "toolu_" + uuid.uuid4().hex[:12]
            out({"type": "assistant", "message": {"id": str(uuid.uuid4()), "content": [{"type": "tool_use", "id": tool_id, "name": name, "input": given}]}})
            out({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": tool_id, "content": answer}]}})
        use("TaskCreate", {"subject": "write it"}, "Task #1 created successfully: write it")
        use("TaskCreate", {"subject": "test it"}, "Task #2 created successfully: test it")
        use("TaskUpdate", {"taskId": "2", "addBlockedBy": ["1"], "owner": "tester"}, "Updated task #2")
        agent = {"description": "#2 test it", "subagent_type": "tester", "prompt": "p"}
        first = ask_permission(tool="Agent", given=agent)
        use("TaskUpdate", {"taskId": "1", "status": "completed"}, "Updated task #1")
        return finish("first %s, then %s" % (first, ask_permission(tool="Agent", given=agent)))
    if "#work" in text or text.startswith("[phx · delivery check"):
        time.sleep(0.2)
        todo = next_of("turns")
        for name, given in todo.get("calls", []):
            tool_id = "toolu_" + uuid.uuid4().hex[:12]
            out({"type": "assistant", "message": {"id": str(uuid.uuid4()), "content": [{"type": "tool_use", "id": tool_id, "name": name, "input": given}]}})
            out({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": tool_id, "content": "ok"}]}})
        for path, content in todo.get("files", {}).items():
            with open(path, "w") as f:
                f.write(content)
        if "tasks" in todo:
            tasks = [{"content": c, "status": s} for c, s in todo["tasks"].items()]
            out({"type": "assistant", "message": {"id": str(uuid.uuid4()), "content": [{"type": "tool_use", "id": "toolu_" + uuid.uuid4().hex[:12], "name": "TodoWrite", "input": {"todos": tasks}}]}})
        return finish(todo.get("say", "Done, all of it."))
    if "#hand" in text:
        ask_permission(tool="mcp__deepseek__delegate_code", given={"task": "fix it", "level": "flash"})
        return finish("handed")
    if "#perm" in text or "#push" in text:
        decision = ask_permission("git push" if "#push" in text else "ls")
        if decision is None:
            return finish("", is_error=True)
        return finish("allowed" if decision == "allow" else "denied")
    replay(msg)
    if "#steps" in text:
        if not stream(100):
            return finish("", is_error=True)
        while pending:
            taken = pending.pop(0)
            log({"taken_in": text_of(taken["message"]["content"])})
            replay(taken)
    words = 300 if "#slow" in text else 20
    if not stream(words, forever="#forever" in text):
        return finish("", is_error=True)
    code = "\n```js\nconst a = 1\n```" if "#code" in text else ""
    finish("answer: " + text.strip().split("\n")[-1][-40:] + code)


while True:
    msg = pending.pop(0) if pending else inbox.get()
    if msg is None:
        break
    if msg.get("type") == "user":
        run_turn(msg)
    elif msg.get("type") == "control_request" and msg.get("request", {}).get("subtype") == "cancel_async_message":
        cancel(msg)
    elif msg.get("type") == "control_request" and msg.get("request", {}).get("subtype") == "interrupt":
        log({"control": "interrupt-idle"})
        out({"type": "control_response", "response": {"subtype": "success", "request_id": msg.get("request_id")}})
    elif msg.get("type") == "control_request" and msg.get("request", {}).get("subtype") == "stop_task":
        log({"control": "stop_task"})
        task = {"type": "system", "task_id": msg["request"]["task_id"]}
        out({**task, "subtype": "task_updated", "patch": {"status": "killed"}})
        out({**task, "subtype": "task_notification", "status": "stopped", "summary": ""})
        out({"type": "control_response", "response": {"subtype": "success", "request_id": msg.get("request_id"), "response": {}}})
