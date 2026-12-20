"""Pregenerates the areas of a cave census set (tools/soulgen-render/data/*-areas.txt) in one
world folder with Soulshale's Vanilla generator or SoulGen, and keeps the world: a fresh server
folder, every area as a square of the set's edge (plus one chunk around it, so the census finds
only full chunks), saved and stopped.

  pregen.py --server <soulshale binary> --folder <server folder> --areas <set file>
            [--plugin <soulgen plugin folder>] [--generator soulgen|vanilla] [--preset NAME]
            [--seed S] [--edge 512]
"""

import argparse
import re
import shutil
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "bench"))
import pregen as bench  # noqa: E402


def area(control, dimension, center, radius):
    """Pregenerates the square around block `center`; returns its chunks. Every area of a set
    has as many chunks, so the finish line is told from its RCON echo, not by its count."""
    x, z = center
    deadline = time.monotonic() + 600
    while True:
        feedback = bench.command(control, f"soulshale pregen start {dimension} center {x} {z} "
                                          f"radius {radius} shape square")
        found = re.search(r"Chunks: ([\d,.]+)", feedback)
        if found or "already" not in feedback or time.monotonic() > deadline:
            break
        time.sleep(1)
    if not found:
        sys.exit(f"the pregeneration did not start: {feedback}")
    bench.command(control, "soulshale pregen confirm")
    while True:
        message = control.read()
        line = message.get("line", "")
        done = bench.FINISHED.search(line)
        if message.get("event") != "log" or not done or "RCON:" in line:
            continue
        if done.group(1) == "cancelled":
            sys.exit("the pregeneration was cancelled")
        return int(re.sub(r"\D", "", found.group(1)))


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--server", type=Path, required=True)
    parser.add_argument("--folder", type=Path, required=True)
    parser.add_argument("--areas", type=Path, required=True)
    parser.add_argument("--plugin", type=Path)
    parser.add_argument("--generator", default="soulgen", choices=["soulgen", "vanilla"])
    parser.add_argument("--preset", help="SoulGen's built-in preset (default: its defaults)")
    parser.add_argument("--seed", default="soulgen")
    parser.add_argument("--edge", type=int, default=512)
    args = parser.parse_args()
    args.profile, args.dimension = "balanced", "minecraft:overworld"
    centres = []
    for line in args.areas.read_text().splitlines():
        line = line.strip()
        if line and not line.startswith("#"):
            _, x, z = line.split()
            centres.append((int(x), int(z)))
    shutil.rmtree(args.folder, ignore_errors=True)
    plugin = args.plugin.resolve() if args.plugin else None
    generator = bench.GENERATORS[args.generator]
    if args.preset and generator:
        generator += f":{args.preset}"
    bench.prepare(args.folder, args, generator, plugin)
    with open(args.folder / "server.log", "w") as log:
        server = bench.subprocess.Popen([str(args.server.resolve())], cwd=args.folder,
                                        stdin=bench.subprocess.DEVNULL, stdout=log,
                                        stderr=bench.subprocess.STDOUT)
    try:
        control, version = bench.connect(args.folder, server)
        start, chunks = time.monotonic(), 0
        for centre in centres:
            chunks += area(control, args.dimension, centre, args.edge // 2 + 16)
        total = time.monotonic() - start
        control.request("save")
        server.terminate()
        server.wait(180)
    finally:
        if server.poll() is None:
            server.kill()
            server.wait()
    print(f"{args.generator}: {len(centres)} areas, {chunks} chunks in {total:.0f} s "
          f"(Soulshale {version})")


if __name__ == "__main__":
    main()
