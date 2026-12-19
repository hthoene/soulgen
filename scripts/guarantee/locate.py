"""Runs `locate structure` for each structure through a Soulshale control socket and prints one
JSON line per structure: {"structure", "x", "z", "distance", "seconds"} or {"structure",
"error"}. The console runs it from the world spawn. Runs where the socket is: locally with
control.py from scripts/testserver, or on the test server with control.py's code sent ahead
of this file on stdin (`{ control.py without its main call; locate.py; } | ssh host python3 -`).

  locate.py <socket> [--dimension <id>] [--stop] <structure id>...
"""

import json
import os
import re
import sys
import time

if "Control" not in globals():
    sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "testserver"))
    from control import Control

# "The nearest minecraft:village_plains is at [123, ~, -456] (482 blocks away)"
FOUND = re.compile(r"at \[(-?\d+), [^,]+, (-?\d+)\] \((\d+) blocks away\)")


def locate(control, dimension, structure):
    """The answer for one structure; a failed command's error counts as not found."""
    line = f"execute in {dimension} run locate structure {structure}"
    control.next_id += 1
    request = {"op": "run", "line": line, "source": "console", "id": control.next_id}
    control.sock.sendall((json.dumps(request) + "\n").encode())
    started = time.monotonic()
    while True:
        message = control.receive()
        if message.get("id") == control.next_id:
            break
    seconds = round(time.monotonic() - started, 2)
    feedback = " ".join(message.get("feedback", [])) or message.get("error", "")
    found = FOUND.search(feedback)
    if not message.get("ok") or not found:
        return {"structure": structure, "error": feedback or "no answer", "seconds": seconds}
    x, z, distance = (int(v) for v in found.groups())
    return {"structure": structure, "x": x, "z": z, "distance": distance, "seconds": seconds}


def main():
    args = sys.argv[1:]
    if not args:
        sys.exit(__doc__)
    path, rest = args[0], args[1:]
    dimension, stop = "minecraft:overworld", False
    structures = []
    while rest:
        arg = rest.pop(0)
        if arg == "--dimension":
            dimension = rest.pop(0)
        elif arg == "--stop":
            stop = True
        else:
            structures.append(arg)
    control = Control(path)
    for structure in structures:
        print(json.dumps(locate(control, dimension, structure)), flush=True)
    if stop:
        control.request("stop")


if __name__ == "__main__":
    main()
