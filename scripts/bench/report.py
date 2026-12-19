"""Turns the JSON lines of scripts/bench/pregen.py into a Markdown report: the median of each
generator's runs and SoulGen against Vanilla (ARCHITECTURE "Budgets": chunk rate >= 90 %).

  report.py <title> <results.jsonl>
"""

import json
import statistics
import sys

COLUMNS = [
    ("chunks_per_s", "chunks/s"),
    ("cpu_ms_per_chunk", "CPU ms/chunk"),
    ("rss_start_mib", "RSS start MiB"),
    ("rss_steady_mib", "RSS steady MiB"),
    ("rss_peak_mib", "RSS peak MiB"),
    ("rss_after_mib", "RSS after MiB"),
    ("disk_mib_per_1000_chunks", "disk MiB/1000 chunks"),
]


def main():
    title, path = sys.argv[1], sys.argv[2]
    runs = [json.loads(line) for line in open(path) if line.strip()]
    if not runs:
        sys.exit(f"no runs in {path}")
    first = runs[0]
    print(f"# Pregen benchmark: {title}\n")
    where = (f"squares around {'; '.join(f'{x}, {z}' for x, z in first['squares'])}"
             if first.get("squares")
             else f"{first['areas']} squares on the circle through {first['center']}, "
             f"{first['center']}" if first.get("areas", 1) > 1
             else f"square around {first['center']}, {first['center']}" if "center" in first
             else "one square")
    print(f"{first['version']}; {first['dimension']}; profile {first['profile']}; "
          f"{first['chunks']} chunks measured per run ({where}); budget "
          f"{first['cpu']} cores, {first['memory_budget_mib']} MiB; median of "
          f"{max(r['run'] for r in runs)} run(s); load average up to "
          f"{max(r.get('load_1m', 0) for r in runs)} (the server adds about its cores; more: "
          f"other work ran, the numbers are noisy).\n")
    print("| generator | " + " | ".join(name for _, name in COLUMNS) + " |")
    print("|---|" + "---:|" * len(COLUMNS))
    medians = {}
    for generator in dict.fromkeys(r["generator"] for r in runs):
        own = [r for r in runs if r["generator"] == generator]
        medians[generator] = {k: statistics.median(r[k] for r in own) for k, _ in COLUMNS}
        cells = " | ".join(f"{medians[generator][k]:g}" for k, _ in COLUMNS)
        print(f"| {generator} | {cells} |")
    if {"vanilla", "soulgen"} <= medians.keys():
        v, s = medians["vanilla"], medians["soulgen"]
        rate = s["chunks_per_s"] / v["chunks_per_s"] * 100
        verdict = "within" if rate >= 90 else "OUTSIDE"
        print(f"\nSoulGen: {rate:.0f} % of Vanilla's chunk rate ({verdict} the budget of 90 %), "
              f"steady RSS {s['rss_steady_mib'] - v['rss_steady_mib']:+.0f} MiB, "
              f"peak RSS {s['rss_peak_mib'] - v['rss_peak_mib']:+.0f} MiB.")


if __name__ == "__main__":
    main()
