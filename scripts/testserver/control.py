"""Talks to a running Soulshale through its control socket (docs/control-socket.md of Soulshale).
Runs on the test server, as root or the server's user.

  control.py <socket> ready [seconds]       wait until the server answers and is awake
  control.py <socket> run <command line>    run a console command, print its feedback
  control.py <socket> pregen <args>         `soulshale pregen start <args>`, confirm, wait until
                                            it finished (progress on stdout), then save
"""

import json
import re
import socket
import sys
import time


class Control:
    def __init__(self, path):
        self.sock = socket.socket(socket.AF_UNIX)
        self.sock.connect(path)
        self.file = self.sock.makefile("r", encoding="utf-8")
        self.next_id = 0
        self.events = []

    def request(self, op, **fields):
        """Sends a request and returns its answer; events before it are kept for `read`."""
        self.next_id += 1
        fields.update(op=op, id=self.next_id)
        self.sock.sendall((json.dumps(fields) + "\n").encode())
        while True:
            message = self.receive()
            if message.get("id") != self.next_id:
                self.events.append(message)
                continue
            if not message.get("ok"):
                sys.exit(f"{op} failed: {message.get('error')}")
            return message

    def read(self):
        """The next event, the ones that came in while waiting for an answer first."""
        return self.events.pop(0) if self.events else self.receive()

    def receive(self):
        line = self.file.readline()
        if not line:
            sys.exit("the server closed the control socket")
        return json.loads(line)

    def run(self, line):
        for text in self.request("run", line=line, source="console").get("feedback", []):
            print(text)


def ready(path, seconds):
    deadline = time.monotonic() + seconds
    while True:
        try:
            state = Control(path).request("state")
            if state.get("state") == "awake":
                print(f"awake: {state.get('version')}")
                return
        except (OSError, SystemExit):
            pass
        if time.monotonic() > deadline:
            sys.exit(f"the server did not come up within {seconds} s")
        time.sleep(2)


def pregen(path, args):
    control = Control(path)
    control.run(f"soulshale pregen start {args}")
    control.run("soulshale pregen confirm")
    end = re.compile(r"Pregeneration of .* (finished|cancelled)")
    while True:
        message = control.read()
        line = message.get("line", "")
        if message.get("event") == "log" and "pregen" in line.lower():
            print(line, flush=True)
            if found := end.search(line):
                if found.group(1) == "cancelled":
                    sys.exit("the pregeneration was cancelled")
                break
    control.request("save")
    print("saved")


def main():
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    path, command, rest = sys.argv[1], sys.argv[2], sys.argv[3:]
    if command == "ready":
        ready(path, int(rest[0]) if rest else 180)
    elif command == "run":
        Control(path).run(" ".join(rest))
    elif command == "pregen":
        pregen(path, " ".join(rest))
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
