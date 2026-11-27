"""Fake OpenAI-compatible translator for the Windows VM smoke test.

Runs on the host; the guest reaches it at http://10.0.2.100:8080 (a
guestfwd on the host-only network). It "translates" by replacing each
run of Japanese/Chinese characters with an English word and keeps
everything else (codes, markers) intact, so a translated game boots with
visibly changed text.

usage: python3 -I fake-llm.py [HOST:PORT]   (default 127.0.0.1:18081)
"""

import json
import re
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

MODEL = "fake-mt"


CJK = re.compile(r"[\u3000-\u30ff\u3400-\u9fff\uf900-\ufaff\uff00-\uffef]+")


def fake(text):
    """Replace each CJK run with an English word; codes and markers stay."""
    words = iter(["alpha", "bravo", "charlie", "delta", "echo"] * 1000)
    return CJK.sub(lambda m: next(words), text)


def answer(user):
    if user.startswith("Reply with exactly: OK"):
        return "OK"
    for line in user.splitlines():
        if line.startswith("STRING TO TRANSLATE: "):
            return fake(line[len("STRING TO TRANSLATE: "):].strip())
    lines = user.strip().splitlines()
    last = lines[-1] if lines else ""
    try:
        value = json.loads(last)
    except ValueError:
        value = None
    if isinstance(value, list):
        out = []
        for item in value:
            text = item if isinstance(item, str) else (item or {}).get("t", "")
            out.append(fake(text))
        return json.dumps(out, ensure_ascii=False)
    if isinstance(value, dict):
        return json.dumps({k: "ok" for k in value} or {"a": "ok"})
    numbered = []
    for line in lines:
        m = re.match(r"^(\d+)\t(.*)$", line)
        if m:
            try:
                text = json.loads(m.group(2))
            except ValueError:
                continue
            numbered.append(f"{m.group(1)}\t{json.dumps(fake(text), ensure_ascii=False)}")
    if numbered:
        return "\n".join(numbered)
    return fake(last)


class Handler(BaseHTTPRequestHandler):
    def _send(self, body, status=200):
        data = json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        if self.path.rstrip("/").endswith("/models"):
            self._send({"object": "list", "data": [{"id": MODEL, "object": "model"}]})
        elif self.path == "/api/tags":
            self._send({"models": [{"name": MODEL}]})
        else:
            self._send({"error": "not found"}, 404)

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers.get("Content-Length", 0))) or b"{}")
        if not self.path.endswith("/chat/completions"):
            self._send({"error": "not found"}, 404)
            return
        user = "\n".join(
            m["content"] if isinstance(m.get("content"), str) else ""
            for m in body.get("messages", []) if m.get("role") == "user")
        content = answer(user)
        self._send({
            "id": "fake", "object": "chat.completion", "model": body.get("model", MODEL),
            "choices": [{"index": 0, "finish_reason": "stop",
                         "message": {"role": "assistant", "content": content}}],
            "usage": {"prompt_tokens": len(user) // 3, "completion_tokens": len(content) // 3,
                      "total_tokens": (len(user) + len(content)) // 3},
        })

    def log_message(self, fmt, *args):
        sys.stderr.write("fake-llm: " + (fmt % args) + "\n")


def main():
    host, port = (sys.argv[1] if len(sys.argv) > 1 else "127.0.0.1:18081").rsplit(":", 1)
    ThreadingHTTPServer((host, int(port)), Handler).serve_forever()


if __name__ == "__main__":
    main()
