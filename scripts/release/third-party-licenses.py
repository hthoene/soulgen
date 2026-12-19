#!/usr/bin/env python3
"""Writes THIRD-PARTY-LICENSES of the SoulGen plugin: the licences and notices of every crate its
library is built from besides SoulGen itself, read with cargo-about for the given targets.

    scripts/release/third-party-licenses.py --target <triple>... --output <file>

The licences must be in the allow list of deny.toml: a crate without a readable licence or with
another one fails, so a new dependency cannot ship without its notice.
"""

import argparse
import json
import subprocess
import sys
import tempfile
import textwrap
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
MANIFEST = ROOT / "crates/soulgen-plugin/Cargo.toml"
RULE = "=" * 79


def cargo_about(targets):
    allow = tomllib.loads((ROOT / "deny.toml").read_text(encoding="utf-8"))["licenses"]["allow"]
    config = {
        "accepted": allow,
        "targets": targets,
        "ignore-build-dependencies": True,
        "ignore-dev-dependencies": True,
    }
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "about.toml"
        # TOML from JSON: the values are strings, lists of strings and booleans.
        path.write_text("".join(f"{key} = {json.dumps(value)}\n" for key, value in config.items()))
        out = Path(tmp) / "about.json"
        cmd = ["cargo", "about", "generate", "--format", "json", "--fail", "--locked",
               "-c", str(path), "-m", str(MANIFEST), "-o", str(out)]
        try:
            subprocess.run(cmd, check=True, cwd=ROOT)
        except subprocess.CalledProcessError as e:
            sys.exit(f"cargo about failed ({e.returncode}); install it with "
                     "`cargo install --locked cargo-about --features cli`")
        return json.loads(out.read_text(encoding="utf-8"))


def own(package):
    return package.get("source") is None


def section(title, body):
    title = "\n".join(textwrap.wrap(title, len(RULE), break_on_hyphens=False))
    return f"{RULE}\n{title}\n{RULE}\n\n{body.strip()}\n\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--target", action="append", dest="targets", required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    about = cargo_about(args.targets)
    crates = sorted(
        (c for c in about["crates"] if not own(c["package"])),
        key=lambda c: (c["package"]["name"], c["package"]["version"]),
    )
    out = [
        "Third-party software in SoulGen\n\n"
        "The SoulGen plugin library contains the following third-party software. Each part is\n"
        "used under the licence named for it; the licence texts and notices follow below.\n"
        "SoulGen itself is licensed under the Apache License, Version 2.0 (LICENSE, NOTICE).\n\n"
        f"Built for: {', '.join(args.targets)}\n\n"
    ]
    listing = []
    for c in crates:
        p = c["package"]
        where = p.get("repository") or f"https://crates.io/crates/{p['name']}"
        listing.append(f"{p['name']} {p['version']}  ({c['license']})\n    {where}")
    listing.append("Rust standard library  (MIT OR Apache-2.0)\n    https://github.com/rust-lang/rust")
    out.append(section("Components", "\n".join(listing)))
    # One entry per text; texts that differ only in white space are the same.
    texts = {}
    for lic in about["licenses"]:
        users = {f"{u['crate']['name']} {u['crate']['version']}"
                 for u in lic["used_by"] if not own(u["crate"])}
        if users:
            key = (lic["id"], " ".join(lic["text"].split()))
            texts.setdefault(key, (lic["text"], set()))[1].update(users)
    for (spdx, _), (text, users) in sorted(texts.items(), key=lambda t: (t[0][0], sorted(t[1][1]))):
        out.append(section(f"{spdx}, used by: {', '.join(sorted(users))}", text))
    result = "".join(out).rstrip() + "\n"
    result = "\n".join(line.rstrip() for line in result.split("\n"))
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(result, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
