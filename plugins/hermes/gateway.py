"""Un cliente del servicio de Hermes por perfil. Solo se conecta a un servicio local ya abierto."""

import asyncio
import json
import os
from pathlib import Path
import sys
import threading
import uuid


def card(prompt):
    """Si la tarjeta recortaría algo, la decisión se queda en Hermes."""
    choices = prompt.get("choices") or []
    if prompt["kind"] == "clarify":
        question = prompt.get("question")
        if (not question or len(question) > 600 or len(choices) > 12
                or any(not isinstance(c, str) or not c or len(c) > 200 for c in choices)):
            return None
        return {"kind": "question", "input": {"questions": [{
            "question": question, "multiSelect": prompt.get("multi_select") is True,
            "options": [{"label": c} for c in choices],
        }]}}
    if prompt["kind"] != "approval" or not {"once", "deny"}.issubset(choices):
        return None
    # Los lotes necesitan una selección de trabajos. Ocultar una fila cambiaría lo aprobado.
    if prompt.get("jobs"):
        return None
    meta = {"kind", "prompt_id", "execution_generation", "choices", "timeout_s", "created_at", "deadline_at"}
    details = {k: v for k, v in prompt.items() if k not in meta}
    edit = details.pop("edit", None)
    if edit:
        if not edit.get("path") or not isinstance(edit.get("new_text"), str):
            return None
        details["file_path"] = edit["path"]
        if edit.get("old_text") is None:
            tool = "Write"
            details["content"] = edit["new_text"]
        else:
            tool = "Edit"
            details.update(old_string=edit["old_text"], new_string=edit["new_text"])
        details["edit"] = {k: v for k, v in edit.items() if k not in {"path", "old_text", "new_text"}}
    elif isinstance(details.get("command"), str) and details["command"].strip():
        tool = "Bash" if "approval_kind" not in details else "Hermes"
    else:
        return None
    encoded = json.dumps(details, ensure_ascii=False, separators=(",", ":"))
    if len(encoded.encode()) > 400_000 or any(s in encoded for s in ("«redacted", "[REDACTED", "***")):
        return None
    return {"kind": "permission", "tool": tool, "input": details}


class Viewer:
    def __init__(self, client, emit):
        self.client = client
        self.emit = emit
        self.subscriptions = {}
        self.pending = {}
        self.seen = set()

    async def rpc(self, method, **params):
        return await asyncio.wait_for(self.client.rpc(method, **params), timeout=12)

    def offer(self, sid, prompt):
        key = (sid, prompt["execution_generation"], prompt["prompt_id"])
        if key in self.seen:
            return
        self.seen.add(key)
        request = card(prompt)
        if request:
            name = uuid.uuid4().hex
            self.pending[name] = (key, prompt)
            self.emit("ask", sid, id=name, request=request)
        else:
            self.emit("external", sid, kind=prompt["kind"])

    def close(self, name, here=False):
        (sid, _, _), _ = self.pending.pop(name)
        self.emit("closed", sid, id=name, here=here)

    def snapshot(self, snap):
        sid = snap["session_id"]
        self.subscriptions[sid] = snap["subscription_id"], snap["replay_epoch"], snap["last_sequence"]
        prompts = snap.get("prompts") or []
        waiting = {(p["execution_generation"], p["prompt_id"]) for p in prompts}
        for name, (key, _) in list(self.pending.items()):
            if key[0] == sid and key[1:] not in waiting:
                self.close(name)
        self.seen = {k for k in self.seen if k[0] != sid or k[1:] in waiting}
        for prompt in prompts:
            self.offer(sid, prompt)
        if snap.get("todo_state"):
            self.emit("todo.updated", sid, data=snap["todo_state"])
        usage = (snap.get("info") or {}).get("usage")
        if usage:
            self.emit("session.usage", sid, data=usage)

    async def resume(self, sid):
        snap = await self.rpc("session.resume", session_id=sid, omit_messages=True)
        # Nunca aceptar una coincidencia por prefijo, otra conversación ni un canal de mensajería.
        info = snap.get("info") or {}
        if (snap["session_id"] != sid or info.get("archived")
                or info.get("source") not in {"gui", "desktop", "cli", "local", "tui", "acp", "tool", "oneshot"}):
            raise ValueError("session")
        self.snapshot(snap)
        return snap

    async def forget(self, sid):
        old = self.subscriptions.pop(sid, None)
        for name, (key, _) in list(self.pending.items()):
            if key[0] == sid:
                self.close(name)
        self.seen = {key for key in self.seen if key[0] != sid}
        if old:
            await self.rpc("session.detach", session_id=sid, subscription_id=old[0])

    async def send(self, command):
        sid, text, mid = command["session"], command["text"], command["id"]
        queue = text.startswith("/queue ")
        if queue:
            text = text[7:].strip()
        if not text.strip():
            raise ValueError("empty")
        if sid:
            snap = await self.resume(sid)
        else:
            snap = await self.rpc("session.create", request_id=mid, source="gui", cwd=str(Path.home()))
            sid = snap["session_id"]
            self.snapshot(snap)
        if snap["running"] and not queue and not snap.get("prompts"):
            try:
                steer = await self.rpc("session.steer", session_id=sid, text=text,
                                       execution_generation=snap["execution_generation"])
            except Exception as exc:
                # Si se perdió la confirmación no sabemos si llegó. Reenviarlo podría duplicarlo.
                if str(exc) != "stale_generation":
                    raise
            else:
                if steer.get("status") == "queued":
                    return sid
                if steer.get("status") != "rejected" or steer.get("delivered") is not False:
                    raise ValueError("steer")
        receipt = await self.rpc("prompt.submit", session_id=sid, input_id=mid, text=text)
        if not receipt.get("admission_id") or receipt.get("status") not in ("queued", "started", "terminal"):
            raise ValueError("receipt")
        if receipt["status"] == "terminal" and receipt.get("outcome") != "completed":
            raise ValueError("terminal")
        return sid

    async def answer(self, command):
        sid, name = command["session"], command["id"]
        if name not in self.pending or self.pending[name][0][0] != sid:
            return
        (_, generation, pid), prompt = self.pending[name]
        reply = command.get("answer") or {}
        action = reply.get("action")
        target = dict(session_id=sid, prompt_id=pid, execution_generation=generation)
        here = False
        try:
            if prompt["kind"] == "clarify" and action == "answer":
                answer = reply["answers"].get(prompt["question"])
                if not isinstance(answer, str) or not answer.strip():
                    return
                result = await self.rpc("clarify.respond", **target, answer=answer)
            elif prompt["kind"] == "approval" and action in ("once", "deny") and action in prompt["choices"]:
                result = await self.rpc("approval.respond", **target, choice=action)
            else:
                return
            here = result.get("status") == "resolved" and result.get("prompt_id") == pid
            if here and action == "deny" and reply.get("text"):
                # El motivo solo corresponde al turno que acabamos de denegar.
                result = await self.rpc("session.steer", session_id=sid, execution_generation=generation,
                                        text=reply["text"])
                here = result.get("status") == "queued"
        finally:
            self.close(name, here)

    async def event(self, event):
        sid = event.get("session_id")
        if sid not in self.subscriptions:
            return
        sub, epoch, seq = self.subscriptions[sid]
        if event.get("replay_epoch") == epoch and event.get("seq", 0) <= seq:
            return
        self.subscriptions[sid] = sub, event.get("replay_epoch"), event.get("seq", 0)
        kind, data = event.get("type"), event.get("payload") or {}
        if kind == "session.replay_gap":
            await self.resume(sid)
        elif kind in ("approval.request", "clarify.request"):
            self.offer(sid, data)
        elif kind in ("approval.settled", "clarify.settled"):
            key = (sid, data["execution_generation"], data["prompt_id"])
            for name, (target, _) in list(self.pending.items()):
                if key == target:
                    self.close(name)
            self.emit("settled", sid)
        elif kind in ("message.delta", "message.interim", "message.start", "message.complete"):
            text = (data.get("text") or "")[:100000]
            self.emit(kind, sid, text=text if kind == "message.delta" else text.lstrip("\n"),
                      segment=data.get("segment"))
        elif kind in ("session.usage", "todo.updated", "tool.start", "tool.complete") or kind.startswith("subagent."):
            fields = ("context_tokens", "context_length", "last_turn_tokens", "model", "todos", "tool_id",
                      "name", "args", "subagent_id", "parent_id", "goal", "status", "tool_name")
            self.emit(kind, sid, data={k: data[k] for k in fields if k in data})
            if kind == "tool.complete" and data.get("image_path") and data.get("name") in (
                    "computer_use", "browser_exec", "image_generate", "vision_analyze"):
                self.emit("image", sid, id=uuid.uuid4().hex, tool=data["name"], path=data["image_path"])

    async def command(self, cmd):
        sid, kind = cmd["session"], cmd["type"]
        if kind == "send":
            try:
                sid = await self.send(cmd)
            except Exception:
                self.emit("result", sid, id=cmd["id"], ok=False)
            else:
                self.emit("result", sid, id=cmd["id"], ok=True)
        elif kind == "answer":
            await self.answer(cmd)
        elif kind in ("watch", "forget"):
            # Un chat cerrado mientras nos conectábamos no debe dejar sin servicio a los demás.
            try:
                if kind == "forget":
                    await self.forget(sid)
                elif sid not in self.subscriptions:
                    await self.resume(sid)
            except (ValueError, TimeoutError):
                pass


async def main():
    # Ningún diagnóstico de las bibliotecas de Hermes puede confundirse con un mensaje del plugin.
    output, sys.stdout = sys.stdout, sys.stderr
    sys.path.insert(0, str(Path(sys.prefix).parent))
    from hermes_cli.gateway_client import connect_gateway
    from hermes_cli.gateway_runtime import attachable, discover_gateway_endpoint
    from hermes_constants import get_hermes_home

    home = Path(os.environ["HERMES_HOME"]).resolve()
    if get_hermes_home().resolve() != home:
        return
    owner = discover_gateway_endpoint(home)
    if not attachable(owner):
        return

    def emit(event_type, sid, **fields):
        print(json.dumps(dict(type=event_type, session=sid, **fields), ensure_ascii=False), file=output, flush=True)

    loop = asyncio.get_running_loop()
    inbox = asyncio.Queue()

    def read():
        try:
            for line in sys.stdin:
                loop.call_soon_threadsafe(inbox.put_nowait, json.loads(line))
        finally:
            loop.call_soon_threadsafe(inbox.put_nowait, None)

    threading.Thread(target=read, daemon=True).start()
    async with connect_gateway(endpoint=owner.endpoint) as client:
        emit("ready", "")
        viewer = Viewer(client, emit)
        # Un único consumidor ordena la decisión y el aviso de cierre que provoca en todas las ventanas.
        incoming = asyncio.create_task(inbox.get())
        event = asyncio.create_task(client.events.get())
        while True:
            await asyncio.wait((incoming, event), return_when=asyncio.FIRST_COMPLETED)
            if event.done():
                frame = event.result()
                if isinstance(frame, Exception):
                    return
                await viewer.event(frame.get("params", {}))
                event = asyncio.create_task(client.events.get())
            if incoming.done():
                cmd = incoming.result()
                if cmd is None:
                    return
                await viewer.command(cmd)
                incoming = asyncio.create_task(inbox.get())


if __name__ == "__main__":
    asyncio.run(main())
