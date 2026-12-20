"""End-to-end world generation benchmark (docs/ROADMAP.md T2): pregenerates the same area with
the same seed in fresh worlds of Soulshale's Vanilla generator and of SoulGen (one dimension,
the Overworld by default), and measures the chunk rate and the server's memory. Runs on the
machine measured (`scripts/bench-pregen.sh` starts it locally or on the test server); prints one
JSON object per run on stdout.

Each run: a fresh server folder, the server started with a fixed CPU and memory budget (the
test server's by default), a warm-up square around 0, 0 (tables and caches built), then the
measured square far away. Chunk rate and CPU time per chunk are taken from `confirm` until the
finish line; RSS is sampled every 0.25 s meanwhile.

  pregen.py --server <soulshale binary> --plugin <soulgen plugin folder> --work <dir>
            [--generators vanilla,soulgen,vanilla_caves] [--dimension D] [--runs N] [--radius R] [--warm-up W]
            [--center C] [--areas N | --squares=X,Z;...] [--seed S] [--profile P] [--cpu N]
            [--memory MiB] [--cave-square X,Z | --cave-square none] [--cave-radius R]

With --areas N the measured squares are N, evenly on the circle around 0, 0 through C, C (the
first at C, C): SoulGen's biomes are far larger than Vanilla's, so one square holds only a few
of them, and its chunk rate is that of those biomes, not the world's. --squares measures the
squares around the given block positions instead (e.g. only land).

After them each run measures one cave-heavy square on its own (--cave-square, default the
SoulGen inland area of docs/design/caves.md section 1 at seed `soulgen`: mountains with twice
Vanilla's cave air; --cave-radius, default 512): its chunk rate and CPU time per chunk show what
caves cost. It is not part of the RSS plateau nor of the main chunk rate.
"""

import argparse
import json
import math
import os
import re
import shutil
import socket
import statistics
import subprocess
import sys
import threading
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "testserver"))
from control import Control  # noqa: E402

GENERATORS = {
    "vanilla": None,
    "soulgen": "plugin:soulgen",
    # SoulGen's surface over Vanilla's underground: what the cave plan costs.
    "vanilla_caves": "plugin:soulgen:vanilla_caves",
}
FINISHED = re.compile(r"Pregeneration of .* (finished: ([\d,.]+) chunks|cancelled)")
PAGE_KIB = os.sysconf("SC_PAGE_SIZE") / 1024
TICKS = os.sysconf("SC_CLK_TCK")


def status_kib(pid, field):
    """A memory field of /proc/<pid>/status (VmRSS, VmHWM) in KiB."""
    with open(f"/proc/{pid}/status") as f:
        for line in f:
            if line.startswith(field + ":"):
                return int(line.split()[1])
    return 0


def cpu_seconds(pid):
    """User and system CPU time of the process so far."""
    with open(f"/proc/{pid}/stat") as f:
        fields = f.read().rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / TICKS


class Sampler(threading.Thread):
    """Samples the RSS of a process until stopped."""

    def __init__(self, pid):
        super().__init__(daemon=True)
        self.pid, self.samples, self.stopped = pid, [], threading.Event()

    def run(self):
        while not self.stopped.wait(0.25):
            self.samples.append(status_kib(self.pid, "VmRSS"))


def mib(kib):
    return round(kib / 1024, 1)


def free_port():
    with socket.socket() as probe:
        probe.bind(("", 0))
        return probe.getsockname()[1]


def prepare(folder, args, generator, plugin):
    folder.mkdir(parents=True)
    (folder / "eula.txt").write_text("eula=true\n")
    (folder / "server.properties").write_text(
        f"level-seed={args.seed}\nonline-mode=false\nserver-port={free_port()}\n"
    )
    toml = (f'profile = "{args.profile}"\n\n[storage]\nworld-format = "anvil"\n\n'
            '[admin]\ncontrol-socket = "control.sock"\n')
    if generator:
        toml += f'\n[worlds."{args.dimension}".generation]\ngenerator = "{generator}"\n'
        # The package and its library only: no configuration pinned by another world.
        target = folder / "plugins" / "soulgen"
        target.mkdir(parents=True)
        for file in [plugin / "plugin.toml", *plugin.glob("*.so")]:
            shutil.copy(file, target)
    (folder / "soulshale.toml").write_text(toml)


def connect(folder, server, seconds=300):
    """Waits until the server is awake and returns its control connection and version."""
    deadline = time.monotonic() + seconds
    while True:
        if server.poll() is not None:
            sys.exit(f"the server stopped at startup, see {folder / 'server.log'}")
        try:
            control = Control(str(folder / "control.sock"))
            state = control.request("state")
            if state.get("state") == "awake":
                return control, state.get("version", "?")
        except (OSError, SystemExit):
            pass
        if time.monotonic() > deadline:
            sys.exit(f"the server did not come up within {seconds} s")
        time.sleep(1)


def command(control, line):
    """Runs a console command; returns its feedback as one text."""
    return "\n".join(control.request("run", line=line, source="console").get("feedback", []))


def pregen(control, dimension, center, radius):
    """Pregenerates a square around block `center` (x, z); returns (seconds from confirm until
    finished, chunks)."""
    x, z = center
    # The previous pregeneration logs its finish line a moment before it lets a new one start.
    for _ in range(60):
        feedback = command(control, f"soulshale pregen start {dimension} center {x} {z} "
                                    f"radius {radius} shape square")
        found = re.search(r"Chunks: ([\d,.]+)", feedback)
        if found or "already" not in feedback:
            break
        time.sleep(0.5)
    if not found:
        sys.exit(f"the pregeneration did not start: {feedback}")
    chunks = int(re.sub(r"\D", "", found.group(1)))
    start = time.monotonic()
    command(control, "soulshale pregen confirm")
    while True:
        message = control.read()
        found = FINISHED.search(message.get("line", ""))
        if message.get("event") != "log" or not found:
            continue
        if found.group(1) == "cancelled":
            sys.exit("the pregeneration was cancelled")
        # The finish line of an earlier pregeneration may come more than once.
        if int(re.sub(r"\D", "", found.group(2))) == chunks:
            return time.monotonic() - start, chunks


def areas(center, count):
    """The centres of `count` squares, evenly on the circle around 0, 0 through (center,
    center), the first there."""
    radius = math.hypot(center, center)
    start = math.atan2(center, center)
    return [(round(radius * math.cos(start + 2 * math.pi * i / count)),
             round(radius * math.sin(start + 2 * math.pi * i / count))) for i in range(count)]


def measure(args, name, generator, plugin, run):
    folder = args.work / f"{name}-{run}"
    shutil.rmtree(folder, ignore_errors=True)
    prepare(folder, args, generator, plugin)
    env = dict(os.environ,
               SOULSHALE_PERFORMANCE__BUDGET__CPU=str(args.cpu),
               SOULSHALE_PERFORMANCE__BUDGET__MEMORY=str(args.memory))
    command = [str(args.server)]
    if args.cpu < os.cpu_count():
        command = ["taskset", "-c", f"0-{args.cpu - 1}"] + command
    with open(folder / "server.log", "w") as log:
        server = subprocess.Popen(command, cwd=folder, env=env, stdin=subprocess.DEVNULL,
                                  stdout=log, stderr=subprocess.STDOUT)
    try:
        control, version = connect(folder, server)
        pid = server.pid
        rss_start = status_kib(pid, "VmRSS")
        _, warm_up = pregen(control, args.dimension, (0, 0), args.warm_up)
        sampler = Sampler(pid)
        sampler.start()
        cpu0 = cpu_seconds(pid)
        seconds, chunks = 0, 0
        for center in args.squares or areas(args.center, args.areas):
            area_seconds, area_chunks = pregen(control, args.dimension, center, args.radius)
            seconds, chunks = seconds + area_seconds, chunks + area_chunks
        cpu = cpu_seconds(pid) - cpu0
        load = os.getloadavg()[0]
        sampler.stopped.set()
        sampler.join()
        cave = {}
        if args.cave_square:
            cpu1 = cpu_seconds(pid)
            cave_seconds, cave_chunks = pregen(control, args.dimension, args.cave_square,
                                               args.cave_radius)
            cave = {
                "cave_chunks": cave_chunks,
                "cave_chunks_per_s": round(cave_chunks / cave_seconds, 1),
                "cave_cpu_ms_per_chunk": round((cpu_seconds(pid) - cpu1) * 1000 / cave_chunks,
                                               2),
            }
        control.request("save")
        time.sleep(5)
        rss_after = status_kib(pid, "VmRSS")
        peak = status_kib(pid, "VmHWM")
        # SIGTERM saves and stops like `/stop`, without a socket that closes mid-answer.
        server.terminate()
        server.wait(180)
    finally:
        if server.poll() is None:
            server.kill()
            server.wait()
    # The dimension's region files (dimensions/<namespace>/<path>/ since Minecraft 26.1).
    regions = folder / "world" / "dimensions" / Path(*args.dimension.split(":"))
    disk = sum(f.stat().st_size for f in regions.rglob("*.mca"))
    shutil.rmtree(folder)
    # The plateau: RSS over the second half of the measured pregeneration.
    plateau = sampler.samples[len(sampler.samples) // 2:] or [0]
    return {
        "generator": name,
        "run": run,
        "version": version,
        "chunks": chunks,
        "seconds": round(seconds, 2),
        "chunks_per_s": round(chunks / seconds, 1),
        "cpu_ms_per_chunk": round(cpu * 1000 / chunks, 2),
        "rss_start_mib": mib(rss_start),
        "rss_steady_mib": mib(statistics.median(plateau)),
        "rss_peak_mib": mib(peak),
        "rss_after_mib": mib(rss_after),
        # Other load on the machine makes the run slower; see the report.
        "load_1m": round(load, 1),
        "disk_mib_per_1000_chunks": round(
            disk / 1048576 / (warm_up + chunks + cave.get("cave_chunks", 0)) * 1000, 2),
        **cave,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--server", type=Path, required=True)
    parser.add_argument("--plugin", type=Path, required=True)
    parser.add_argument("--work", type=Path, required=True)
    parser.add_argument("--generators", default="vanilla,soulgen")
    parser.add_argument("--dimension", default="minecraft:overworld")
    parser.add_argument("--runs", type=int, default=1)
    parser.add_argument("--radius", type=int, default=1024)
    parser.add_argument("--warm-up", type=int, default=512)
    parser.add_argument("--center", type=int, default=100_000)
    parser.add_argument("--areas", type=int, default=1)
    # One argument (--squares=X,Z;X,Z), so negative coordinates are not taken for options.
    parser.add_argument("--squares", default=None, metavar="X,Z;...",
                        type=lambda squares: [tuple(int(v) for v in xz.split(","))
                                              for xz in squares.split(";")])
    parser.add_argument("--cave-square", default=(2400, -4200), metavar="X,Z|none",
                        type=lambda xz: None if xz == "none"
                        else tuple(int(v) for v in xz.split(",")))
    parser.add_argument("--cave-radius", type=int, default=512)
    parser.add_argument("--seed", default="soulgen")
    parser.add_argument("--profile", default="balanced")
    parser.add_argument("--cpu", type=int, default=6)
    parser.add_argument("--memory", type=int, default=3072)
    args = parser.parse_args()
    args.server, args.plugin = args.server.resolve(), args.plugin.resolve()
    args.cpu = min(args.cpu, os.cpu_count())
    names = args.generators.split(",")
    for name in names:
        if name not in GENERATORS:
            sys.exit(f"unknown generator {name}: one of {', '.join(GENERATORS)}")
    # Alternate the generators, so drift of the machine hits both alike.
    for run in range(1, args.runs + 1):
        for name in names:
            result = measure(args, name, GENERATORS[name], args.plugin, run)
            result.update(dimension=args.dimension, profile=args.profile, center=args.center,
                          areas=args.areas, cpu=args.cpu,
                          squares=[list(xz) for xz in args.squares or []],
                          cave_square=list(args.cave_square or []),
                          memory_budget_mib=args.memory)
            print(json.dumps(result), flush=True)


if __name__ == "__main__":
    main()
