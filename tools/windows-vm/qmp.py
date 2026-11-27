"""Minimal QMP client for the Windows test VM.

usage: qmp.py SOCKET COMMAND [ARGS]
  powerdown | quit | status
  screendump FILE.png
  sendkey KEY [KEY...]          one chord, e.g. sendkey ctrl alt delete
  spamkey KEY SECONDS           press KEY every 0.5 s (boot-from-CD prompt)
  type TEXT                     type ASCII text
  click X Y [right]             absolute click in guest pixels (--size WxH, else probed)
  move X Y
"""

import json
import socket
import sys
import time

import os
import struct


class Qmp:
    def __init__(self, path):
        self.sock = socket.socket(socket.AF_UNIX)
        self.sock.connect(path)
        self.file = self.sock.makefile("rwb")
        self._read()
        self.cmd("qmp_capabilities")

    def _read(self):
        while True:
            line = self.file.readline()
            if not line:
                raise SystemExit("qmp: connection closed")
            msg = json.loads(line)
            if "event" not in msg:
                return msg

    def cmd(self, name, **args):
        req = {"execute": name}
        if args:
            req["arguments"] = args
        self.file.write(json.dumps(req).encode() + b"\n")
        self.file.flush()
        reply = self._read()
        if "error" in reply:
            raise SystemExit(f"qmp: {name}: {reply['error']}")
        return reply.get("return")


KEYMAP = {" ": "spc", "\n": "ret", "\t": "tab", "-": "minus", "=": "equal",
          ".": "dot", ",": "comma", "/": "slash", "\\": "backslash",
          ";": "semicolon", "'": "apostrophe", "[": "bracket_left",
          "]": "bracket_right", "`": "grave_accent"}
SHIFTED = {"_": "minus", "+": "equal", ">": "dot", "<": "comma", "?": "slash",
           "|": "backslash", ":": "semicolon", '"': "apostrophe",
           "{": "bracket_left", "}": "bracket_right", "~": "grave_accent",
           "!": "1", "@": "2", "#": "3", "$": "4", "%": "5", "^": "6",
           "&": "7", "*": "8", "(": "9", ")": "0"}


def keys(*names):
    return [{"type": "qcode", "data": n} for n in names]


def screen_size(q, sock_path):
    """Current guest resolution, read from a fresh screendump's PNG header."""
    shot = os.path.join(os.path.dirname(os.path.abspath(sock_path)), "size-probe.png")
    q.cmd("screendump", filename=shot, format="png")
    with open(shot, "rb") as f:
        w, h = struct.unpack(">II", f.read(24)[16:24])
    os.unlink(shot)
    return w, h


def abs_events(x, y, size):
    w, h = size
    return [
        {"type": "abs", "data": {"axis": "x", "value": int(x * 32767 / (w - 1))}},
        {"type": "abs", "data": {"axis": "y", "value": int(y * 32767 / (h - 1))}},
    ]


def main(argv):
    path, command, *args = argv
    size = None
    if args[:1] == ["--size"]:
        w, h = args[1].split("x")
        size, args = (int(w), int(h)), args[2:]
    q = Qmp(path)
    if command in ("click", "move") and size is None:
        size = screen_size(q, path)
    if command in ("powerdown", "quit"):
        q.cmd("system_powerdown" if command == "powerdown" else "quit")
    elif command == "status":
        print(q.cmd("query-status")["status"])
    elif command == "screendump":
        q.cmd("screendump", filename=args[0], format="png")
    elif command == "sendkey":
        q.cmd("send-key", keys=keys(*args))
    elif command == "spamkey":
        end = time.time() + float(args[1])
        while time.time() < end:
            q.cmd("send-key", keys=keys(args[0]))
            time.sleep(0.5)
    elif command == "type":
        for ch in " ".join(args):
            if ch.isupper():
                q.cmd("send-key", keys=keys("shift", ch.lower()))
            elif ch in SHIFTED:
                q.cmd("send-key", keys=keys("shift", SHIFTED[ch]))
            elif ch.isalnum():
                q.cmd("send-key", keys=keys(ch))
            else:
                q.cmd("send-key", keys=keys(KEYMAP[ch]))
            time.sleep(0.03)
    elif command in ("click", "move"):
        x, y = float(args[0]), float(args[1])
        q.cmd("input-send-event", events=abs_events(x, y, size))
        if command == "click":
            button = "right" if args[2:3] == ["right"] else "left"
            for down in (True, False):
                time.sleep(0.15)  # egui on software GL can miss shorter presses
                q.cmd("input-send-event", events=[
                    {"type": "btn", "data": {"button": button, "down": down}}])
    else:
        raise SystemExit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
