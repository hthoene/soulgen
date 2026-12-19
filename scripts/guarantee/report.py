"""The guarantee report: joins the coverage report's checks (biomes, natural blocks, ores,
diamonds) with the structure check (`locate.py` lines against Vanilla's distances) into one
Markdown report with a pass or fail verdict. Exit 0 when every check passes, 2 when one fails.

  report.py render --coverage <md> --structures <jsonl> --baseline <toml> --world <text>
                   --dimension <id> --timings <name=seconds,...> --out <md>
  report.py baseline <out-toml> --source <text> <seed>=<jsonl>...

`--structures -` marks the structure check as not run (no server to ask). `baseline` stores
the `locate` distances of Vanilla worlds (one `locate.py` output per seed, e.g. from
`guarantee-check.sh --server <bin> --pregen 128 --seed <seed>` runs) as the comparison.
"""

import json
import re
import statistics
import sys
import tomllib

# How far beyond Vanilla's farthest seed a structure may be before the report marks it.
FAR = 2.0
CHECK = re.compile(r"^- (.+?): (pass|FAIL) — (.*)$")


def options(args):
    """`--name value` pairs and the positional arguments."""
    named, positional = {}, []
    while args:
        arg = args.pop(0)
        if arg.startswith("--"):
            named[arg[2:]] = args.pop(0)
        else:
            positional.append(arg)
    return named, positional


def read_jsonl(path):
    with open(path, encoding="utf-8") as f:
        return [json.loads(line) for line in f if line.strip()]


def coverage_parts(path):
    """The coverage report's check rows and its body below the checks, one heading level down."""
    with open(path, encoding="utf-8") as f:
        lines = f.read().splitlines()
    checks = [m.groups() for line in lines if (m := CHECK.match(line))]
    body = [line for line in lines if not CHECK.match(line) and line != "## Checks"]
    body = ["#" + line if line.startswith("#") else line for line in body]
    return checks, "\n".join(body)


def structures_check(results, baseline):
    """The structure check's row and table. A structure counts as missing only when every
    Vanilla seed of the baseline has one within `locate`'s search radius."""
    vanilla = baseline.get("structures", {})
    seeds = len(baseline.get("seeds", []))
    rows, missing, rare, far = [], [], [], []
    for result in results:
        name = result["structure"]
        found = list(vanilla.get(name, {}).get("distances", {}).values())
        median = statistics.median(found) if found else None
        if "distance" not in result:
            if seeds and len(found) == seeds:
                missing.append(name)
                mark = "**missing**"
            else:
                rare.append(name)
                mark = f"not found (Vanilla: {len(found)} of {seeds} seeds)"
            rows.append(f"| {short(name)} | – | – | {number(median)} | – | {mark} |")
            continue
        distance = result["distance"]
        ratio = f"{distance / median:.2f}" if median else "–"
        mark = ""
        if found and distance > FAR * max(found):
            far.append(name)
            mark = f"far (> {FAR:g} × Vanilla's farthest)"
        rows.append(
            f"| {short(name)} | {distance} | {result['x']}, {result['z']} | {number(median)} "
            f"| {ratio} | {mark} |"
        )
    detail = f"{len(results) - len(missing) - len(rare)} of {len(results)} found by /locate"
    if missing:
        detail += "; missing: " + ", ".join(short(n) for n in missing)
    if rare:
        detail += "; not found, rare in Vanilla too (not counted): " + ", ".join(
            short(n) for n in rare
        )
    if far:
        detail += f"; {len(far)} far"
    table = (
        "## Structures\n\n"
        "`/locate structure` from spawn (search radius: 100 placement cells). *Vanilla*: the "
        f"median distance over the baseline's seeds ({baseline.get('source', 'no baseline')}).\n\n"
        "| Structure | Distance | At (x, z) | Vanilla | Ratio | |\n"
        "|---|---:|---|---:|---:|---|\n" + "\n".join(rows) + "\n"
    )
    return ("Structures", "FAIL" if missing else "pass", detail), table


def short(name):
    return name.removeprefix("minecraft:")


def number(value):
    return "–" if value is None else f"{value:.0f}"


def render(args):
    named, _ = options(args)
    checks, body = coverage_parts(named["coverage"])
    if named["structures"] == "-":
        checks.append(("Structures", "not run", "no server to ask (--host or --server)"))
        table = ""
    else:
        try:
            with open(named["baseline"], "rb") as f:
                baseline = tomllib.load(f)
        except FileNotFoundError:
            baseline = {}
        row, table = structures_check(read_jsonl(named["structures"]), baseline)
        checks.append(row)
    failed = [name for name, verdict, _ in checks if verdict != "pass"]
    timings = [part.split("=") for part in named["timings"].split(",") if part]
    total = sum(float(seconds) for _, seconds in timings)
    out = [
        "# Guarantee check\n",
        f"World: `{named['world']}`, dimension `{named['dimension']}`.\n",
        f"**Result: {'FAIL' if failed else 'PASS'}**"
        + (f" ({', '.join(failed)})" if failed else "")
        + "\n",
        "| Check | Result | Details |",
        "|---|---|---|",
        *(f"| {name} | {verdict} | {detail} |" for name, verdict, detail in checks),
        "",
        "Time: "
        + ", ".join(f"{name} {float(seconds):.0f} s" for name, seconds in timings)
        + f"; total {total:.0f} s.\n",
        table,
        body,
    ]
    with open(named["out"], "w", encoding="utf-8") as f:
        f.write("\n".join(out))
    for name, verdict, detail in checks:
        print(f"{name}: {verdict} — {detail}")
    print(f"Result: {'FAIL' if failed else 'PASS'} ({named['out']})")
    return 2 if failed else 0


def baseline(args):
    named, positional = options(args)
    out, seeds = positional[0], {}
    for arg in positional[1:]:
        seed, path = arg.split("=", 1)
        seeds[seed] = {r["structure"]: r.get("distance") for r in read_jsonl(path)}
    names = sorted({name for results in seeds.values() for name in results})
    lines = [
        "# Written by scripts/guarantee/report.py baseline; do not edit.",
        f"source = {json.dumps(named['source'])}",
        # Seeds that lack a structure in range still count for the "rare in Vanilla" rule.
        f"seeds = {json.dumps(list(seeds))}",
        "",
    ]
    for name in names:
        lines.append(f'[structures."{name}".distances]')
        for seed, results in seeds.items():
            distance = results.get(name)
            # TOML has no null: a seed without the structure in range is left out.
            if distance is not None:
                lines.append(f'"{seed}" = {distance}')
        lines.append("")
    with open(out, "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")
    return 0


def main():
    command, args = (sys.argv[1], sys.argv[2:]) if len(sys.argv) > 1 else ("", [])
    if command == "render":
        return render(args)
    if command == "baseline":
        return baseline(args)
    sys.exit(__doc__)


if __name__ == "__main__":
    sys.exit(main())
